//! A formula that a person typed, as a file has to have it. Excel calls the whole file broken when one formula
//! in it can't be read, so this lets none through that it doesn't understand.

use crate::Refused;
use crate::formula::{Found, rewrite, words};

/// How deep brackets can go in Excel. It also keeps programs that read one bracket inside of another from
/// running out of memory.
const MAX_DEPTH: usize = 64;
/// The most letters that Excel takes.
const MAX_LENGTH: usize = 8_192;

/// These came after the file format, so a file has `_xlfn.` in front of them. Without that, Excel shows `#NAME?`.
const NEWER: &str = " ACOT ACOTH AGGREGATE ARABIC ARRAYTOTEXT BASE BETA.DIST BETA.INV BINOM.DIST BINOM.DIST.RANGE \
    BINOM.INV BITAND BITLSHIFT BITOR BITRSHIFT BITXOR CEILING.MATH CEILING.PRECISE CHISQ.DIST CHISQ.DIST.RT \
    CHISQ.INV CHISQ.INV.RT CHISQ.TEST COMBINA CONCAT CONFIDENCE.NORM CONFIDENCE.T COT COTH COVARIANCE.P \
    COVARIANCE.S CSC CSCH DAYS DECIMAL ENCODEURL ERF.PRECISE ERFC.PRECISE EXPON.DIST F.DIST F.DIST.RT F.INV \
    F.INV.RT F.TEST FILTERXML FLOOR.MATH FLOOR.PRECISE FORECAST.ETS FORECAST.ETS.CONFINT \
    FORECAST.ETS.SEASONALITY FORECAST.ETS.STAT FORECAST.LINEAR FORMULATEXT GAMMA GAMMA.DIST GAMMA.INV \
    GAMMALN.PRECISE GAUSS HYPGEOM.DIST IFNA IFS IMCOSH IMCOT IMCSC IMCSCH IMSEC IMSECH IMSINH IMTAN ISFORMULA \
    ISOWEEKNUM LOGNORM.DIST LOGNORM.INV MAXIFS MINIFS MODE.SNGL NEGBINOM.DIST NORM.DIST NORM.INV NORM.S.DIST \
    NORM.S.INV NUMBERVALUE PDURATION PERCENTILE.EXC PERCENTILE.INC PERCENTRANK.EXC PERCENTRANK.INC \
    PERMUTATIONA PHI POISSON.DIST QUARTILE.EXC QUARTILE.INC RANK.AVG RANK.EQ RRI SEC SECH SHEET SHEETS SKEW.P \
    STDEV.P STDEV.S SWITCH T.DIST T.DIST.2T T.DIST.RT T.INV T.INV.2T T.TEST TEXTAFTER TEXTBEFORE TEXTJOIN \
    UNICHAR UNICODE VALUETOTEXT VAR.P VAR.S WEBSERVICE WEIBULL.DIST XLOOKUP XMATCH XOR Z.TEST ";

/// These can fill several cells or make names of their own, which a file writes in another way.
const NOT_YET: &str = " ANCHORARRAY BYCOL BYROW CHOOSECOLS CHOOSEROWS DROP EXPAND FILTER GROUPBY HSTACK IMAGE \
    ISOMITTED LAMBDA LET MAKEARRAY MAP MODE.MULT MUNIT PIVOTBY RANDARRAY REDUCE REGEXEXTRACT REGEXREPLACE \
    REGEXTEST SCAN SEQUENCE SINGLE SORT SORTBY TAKE TEXTSPLIT TOCOL TOROW TRIMRANGE UNIQUE VSTACK WRAPCOLS \
    WRAPROWS ";

/// The formula for the file. `typed` has no `=` in front.
pub fn for_file(typed: &str) -> Result<String, Refused> {
    let refuse = |reason: &str| Refused::Content(format!("the formula `{typed}`, {reason}"));
    if typed.chars().count() > MAX_LENGTH {
        return Err(Refused::Content("a formula of this length".into()));
    }
    if !is_complete(typed) {
        return Err(refuse("which isn't complete"));
    }
    let mut unknown = None;
    let formula = rewrite(typed, &mut |found| match found {
        Found::Function(name) => {
            let name = name.to_uppercase();
            let plain = name.trim_start_matches("_XLFN.").trim_start_matches("_XLWS.");
            let is_in = |list: &str| list.contains(&format!(" {plain} "));
            if is_in(NOT_YET) {
                unknown = Some(format!("because {plain} can't be saved yet"));
            }
            Some(if is_in(NEWER) { format!("_xlfn.{plain}") } else { name })
        }
        Found::Reference(reference) => Some(reference.write()),
        _ => None,
    });
    unknown.map_or(Ok(formula), |reason| Err(refuse(&reason)))
}

/// What stands before the next word.
#[derive(Clone, Copy, PartialEq)]
enum Before {
    /// The start, a bracket or a sign such as `+`, so a value has to come.
    Nothing,
    /// The comma or the bracket of a function, where a value can be left out.
    Gap,
    Function,
    /// Cells, or what can give some.
    Cells,
    Value,
}

#[derive(Clone, Copy, PartialEq)]
enum Bracket {
    Function,
    Plain,
    /// `{1,2;3,4}`
    List,
}

/// Whether values and signs take turns, and every bracket has its other half.
pub fn is_complete(formula: &str) -> bool {
    use Before::{Cells, Function, Gap, Nothing, Value};
    let mut before = Nothing;
    let mut open: Vec<Bracket> = Vec::new();
    let mut signs = 0;
    let mut has_space = false;
    let mut words = words(formula).into_iter().peekable();
    while let Some((raw, found)) = words.next() {
        let first = raw.chars().next().unwrap_or(' ');
        if first.is_whitespace() {
            has_space = true;
            continue;
        }
        let is_list = open.last() == Some(&Bracket::List);
        let has_value = matches!(before, Cells | Value);
        // A space between cells means those that are in both.
        let can_begin = !has_value && before != Function;
        let can_be_cells = !is_list && (can_begin || before == Cells && has_space);
        has_space = false;
        before = match (first, &found) {
            (_, Some(Found::Function(_))) if can_be_cells => Function,
            ('(', _) if before == Function => {
                open.push(Bracket::Function);
                Gap
            }
            ('(', _) if can_be_cells => {
                open.push(Bracket::Plain);
                Nothing
            }
            ('{', _) if can_begin && !is_list => {
                open.push(Bracket::List);
                Nothing
            }
            (')', _) if has_value || before == Gap => match open.pop() {
                Some(Bracket::Function | Bracket::Plain) => Cells,
                _ => return false,
            },
            ('}', _) if is_list && has_value => {
                open.pop();
                Value
            }
            (',', _) if open.last() == Some(&Bracket::Function) && before != Nothing => Gap,
            (',', _) if has_value => Nothing,
            (';', _) if has_value && is_list => Nothing,
            ('+' | '-', _) => Nothing,
            ('%', _) if has_value && !is_list => Value,
            (':', _) if before == Cells => Nothing,
            ('<', _) if has_value && !is_list => {
                words.next_if(|(next, _)| matches!(*next, "=" | ">"));
                Nothing
            }
            ('>', _) if has_value && !is_list => {
                words.next_if(|(next, _)| *next == "=");
                Nothing
            }
            ('*' | '/' | '^' | '&' | '=', _) if has_value && !is_list => Nothing,
            ('"', _) if can_begin && raw.len() > 1 && raw.matches('"').count() % 2 == 0 => Value,
            ('#', _) if can_begin && raw.len() > 1 => Value,
            ('0'..='9' | '.', None) if can_begin && raw.parse::<f64>().is_ok() => Value,
            // `[@Amount]` and `Sales[@Amount]` are written in another way.
            (_, Some(Found::Name(_, name))) if name.contains('@') => return false,
            (_, Some(_)) if can_be_cells => Cells,
            ('T' | 't' | 'F' | 'f', None) if can_begin && is_true_or_false(raw) => Value,
            // In another file.
            ('\'', None) if can_be_cells && raw.contains("'!") => Cells,
            ('[', None) if can_be_cells => Cells,
            _ => return false,
        };
        signs = if matches!(before, Nothing) { signs + 1 } else { 0 };
        if open.len() > MAX_DEPTH || signs > MAX_DEPTH {
            return false;
        }
    }
    matches!(before, Cells | Value) && open.is_empty()
}

fn is_true_or_false(word: &str) -> bool {
    word.eq_ignore_ascii_case("TRUE") || word.eq_ignore_ascii_case("FALSE")
}
