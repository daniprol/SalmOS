//! Where the parts of a file have references. Every other place that looks like one makes SalmOS refuse to move
//! rows or columns, because it would be wrong afterwards.

/// What stands in an attribute or a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Cells of this sheet, such as `A1:B2 D4`.
    Areas,
    /// The number of a row of this sheet, counted from 1.
    Row,
    /// The line behind this row or column, counted from 1.
    BreakRow,
    BreakColumn,
    /// A formula, or a reference such as `Sales!A1`.
    Formula,
    /// A formula for all cells of a rule. What has no `$` in it counts from the first of them.
    RuleFormula,
    /// The formula of a name. Without `$` it counts from the cell that uses the name, so it stays.
    NameFormula,
    /// The name of a sheet.
    Sheet,
}

/// What an attribute has. `around` is the element around `element`. All names are without prefix.
pub fn of_attribute(around: &str, element: &str, attribute: &str) -> Option<Kind> {
    Some(match (element, attribute) {
        ("dimension" | "autoFilter" | "sortState" | "sortCondition" | "mergeCell", "ref")
        | ("hyperlink" | "table" | "comment" | "threadedComment" | "location" | "f", "ref")
        | ("nsvFilter" | "worksheetSource" | "rangeSet", "ref")
        | ("conditionalFormatting" | "dataValidation" | "protectedRange", "sqref")
        | ("ignoredError", "sqref")
        | ("c" | "cellWatch" | "inputCells" | "singleXmlCell" | "cellSmartTags", "r")
        | ("f", "r1" | "r2") => Kind::Areas,
        ("row", "r") => Kind::Row,
        ("brk", "id") if around == "rowBreaks" => Kind::BreakRow,
        ("brk", "id") if around == "colBreaks" => Kind::BreakColumn,
        ("hyperlink", "location")
        | ("sp", "textlink")
        | ("controlPr", "linkedCell" | "listFillRange")
        | ("formControlPr", "fmlaLink" | "fmlaRange" | "fmlaGroup" | "fmlaTxbx") => Kind::Formula,
        ("cfvo", "val") => Kind::RuleFormula,
        ("worksheetSource" | "rangeSet", "sheet") => Kind::Sheet,
        _ => return None,
    })
}

/// What the text of an element has.
pub fn of_text(around: &str, element: &str) -> Option<Kind> {
    Some(match (around, element) {
        ("cfRule" | "cfvo" | "dataValidation", "formula" | "formula1" | "formula2" | "f")
        | ("formula1" | "formula2", "f") => Kind::RuleFormula,
        (_, "definedName") => Kind::NameFormula,
        (_, "f" | "calculatedColumnFormula" | "totalsRowFormula")
        | (_, "FmlaLink" | "FmlaRange" | "FmlaPict" | "FmlaTxbx" | "FmlaGroup")
        | (_, "formulaRef") => Kind::Formula,
        (_, "sqref") => Kind::Areas,
        _ => return None,
    })
}

/// Elements with one rule for all cells of an area, which stands in `sqref`.
pub const RULES: [&str; 3] = ["conditionalFormatting", "dataValidation", "sparkline"];

/// Elements that are gone when their cells are.
pub const GO_ALONG: [&str; 16] = [
    "row",
    "c",
    "col",
    "brk",
    "mergeCell",
    "hyperlink",
    "comment",
    "threadedComment",
    "conditionalFormatting",
    "dataValidation",
    "sparkline",
    "ignoredError",
    "protectedRange",
    "cellWatch",
    "sortState",
    "sortCondition",
];

/// Lists that Excel doesn't want without anything in them. Those in others come first.
pub const NOT_EMPTY: [&str; 15] = [
    "cols",
    "mergeCells",
    "hyperlinks",
    "conditionalFormattings",
    "dataValidations",
    "sparklines",
    "sparklineGroup",
    "sparklineGroups",
    "ignoredErrors",
    "protectedRanges",
    "cellWatches",
    "rowBreaks",
    "colBreaks",
    "ext",
    "extLst",
];

/// Elements about how a person looked at the sheet last time. They may stay where they are.
pub const VIEWS: [&str; 1] = ["sheetViews"];

/// Attributes that can look like a cell without being one.
pub const NAMES: [&str; 14] = [
    "name",
    "displayName",
    "uniqueName",
    "caption",
    "codeName",
    "title",
    "descr",
    "tooltip",
    "display",
    "author",
    "val",
    "uid",
    "password",
    "saltValue",
];

/// Elements whose text is only for people.
pub const WORDS: [&str; 8] = ["t", "v", "text", "oddHeader", "oddFooter", "Author", "Macro", "pt"];
