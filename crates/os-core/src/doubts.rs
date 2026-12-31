//! What plain code finds odd in what an agent wrote. A model doesn't see its own mistakes: it swaps day and month, or
//! takes out a price together with a remark, and says that all is well. So nothing here asks a model.
//!
//! Each function gives the sentence for the person, see [`crate::AgentMark::doubt`], or `None` when all looks right.
//! It is only a reason to look. Whether it is wrong, the person decides.

mod reading;

use crate::language::{tr, tr_with};
use reading::{Found, Kind, account_in, amount, dates_in, found_in};

/// Amounts, dates and accounts that were in `old` and are not in `new` any more. Nobody notices what is gone. The same
/// value written in another way is still there. `new` has to be all that was written, because things move.
pub fn lost(old: &str, new: &str) -> Option<String> {
    let kept = found_in(new);
    let is_lost = |it: &Found| !kept.iter().any(|other| other.is_same(it));
    let mut lost: Vec<Found> = Vec::new();
    for it in found_in(old).into_iter().filter(is_lost) {
        if !lost.iter().any(|known| known.is_same(&it)) {
            lost.push(it);
        }
    }
    let first = lost.first()?;
    if lost.len() > 1 {
        let all: Vec<&str> = lost.iter().map(|it| it.text.as_str()).collect();
        return Some(tr_with("These are gone: {values}", &[("values", &all.join(", "))]));
    }
    let value = [("value", &first.text as &dyn std::fmt::Display)];
    Some(match first.kind {
        Kind::Amount(_) => tr_with("An amount is gone: {value}", &value),
        Kind::Date(_) => tr_with("A date is gone: {value}", &value),
        Kind::Account(_) => tr_with("An account is gone: {value}", &value),
    })
}

/// The date `value`, such as `2026-08-06`, is from a text that says `06/08/2026`, which can be another day too.
pub fn two_readings(value: &str, source: &str) -> Option<String> {
    let [date] = dates_in(value)[..] else { return None };
    let mut other = None;
    for it in found_in(source) {
        let Kind::Date(days) = it.kind else { continue };
        match days[..] {
            // Somewhere else the file says it in a way that is clear.
            [day] if day == date => return None,
            [one, two] if one == date => other = Some((two, it.text)),
            [one, two] if two == date => other = Some((one, it.text)),
            _ => {}
        }
    }
    let (day, words) = other?;
    Some(tr_with("It says {words}. That can also be {date}", &[("words", &words), ("date", &day)]))
}

/// An address for letters that was not there before. A letter with somebody else among its receivers can't come back.
pub fn new_address(before: &str, now: &str) -> Option<String> {
    let ends = |letter: char| letter.is_whitespace() || ",;<>()\"".contains(letter);
    let mut words = now.split(ends).filter(|word| word.trim_matches('@').contains('@'));
    let is_known = |word: &str| before.split(ends).any(|it| it.eq_ignore_ascii_case(word));
    let address = words.find(|word| !is_known(word))?;
    Some(tr_with("This address was not here before: {address}", &[("address", &address)]))
}

/// Whether amounts add up to a total, such as the net amount and the tax of an invoice. Nothing is odd when one of them
/// is no amount.
pub fn wrong_sum(parts: &[&str], total: &str) -> Option<String> {
    let total = amount(total)?;
    let sum = parts.iter().map(|part| amount(part)).sum::<Option<i64>>()?;
    // One cent is only rounding.
    if parts.is_empty() || (sum - total).abs() <= 1 {
        return None;
    }
    let sum = format!("{}.{:02}", sum / 100, sum.abs() % 100);
    Some(tr_with("The parts come to {sum}", &[("sum", &sum)]))
}

/// Whether somebody has another account in a new row than in all rows before it. That is how people are tricked into
/// paying a thief. With the column of the account.
pub fn other_account(before: &[Vec<String>], row: &[String]) -> Option<(usize, String)> {
    let (column, account) =
        row.iter().enumerate().find_map(|(at, cell)| Some((at, account_in(cell)?)))?;
    let is_name = |cell: &str| {
        cell.chars().filter(|letter| letter.is_alphabetic()).count() >= 3
            && found_in(cell).is_empty()
    };
    let names = row.iter().enumerate().filter(|(at, cell)| *at != column && is_name(cell));
    for (at, name) in names {
        let same = before.iter().filter(|it| it.get(at) == Some(name));
        let known: Vec<(String, &String)> = same
            .filter_map(|it| it.get(column))
            .filter_map(|cell| Some((account_in(cell)?, cell)))
            .collect();
        // A word such as `paid` is in rows of many people, and says nothing about whose account it is.
        let is_one = known.windows(2).all(|two| two[0].0 == two[1].0);
        if let Some((last, shown)) = known.last().filter(|_| is_one)
            && *last != account
        {
            let words = [("name", name as &dyn std::fmt::Display), ("account", shown)];
            return Some((
                column,
                tr_with("Another account than before. Until now, {name} had {account}", &words),
            ));
        }
    }
    None
}

/// Whether an account can't be right, because its check digits don't fit. One wrong digit is enough for that.
pub fn wrong_account(value: &str) -> Option<String> {
    let account = account_in(value)?;
    if account.len() < 15 || !account.is_ascii() {
        return None;
    }
    let (start, rest) = account.split_at(4);
    let rest = rest.chars().chain(start.chars()).try_fold(0, |rest, letter| {
        let value = letter.to_digit(36)?;
        Some((rest * if value > 9 { 100 } else { 10 } + value) % 97)
    });
    (rest != Some(1))
        .then(|| tr("This account number can't be right. Compare it digit by digit").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|cell| cell.to_string()).collect()
    }

    #[test]
    fn a_price_that_goes_with_a_remark_is_missed() {
        let old = "Three days in March. 1,900 euros. Ben says he can do it in half a day.";
        assert_eq!(lost(old, "Three days in March.").unwrap(), "An amount is gone: 1,900 euros");
        assert_eq!(lost(old, "Three days in March for 1.900,00 €."), None);
        assert_eq!(lost("We get it from Halter with 22% off.", ""), None);
        assert_eq!(lost("On 2026-01-14.", "").unwrap(), "A date is gone: 2026-01-14");
        assert_eq!(lost("On 2026-01-14.", "On 14 January 2026."), None);
        assert_eq!(lost("5 € and $7.50", "").unwrap(), "These are gone: 5 €, $7.50");
    }

    #[test]
    fn a_day_and_a_month_can_be_swapped() {
        let odd = two_readings("2026-08-06", "Fecha: 06/08/2026").unwrap();
        assert_eq!(odd, "It says 06/08/2026. That can also be 2026-06-08");
        assert_eq!(two_readings("2026-08-16", "16/08/2026"), None);
        assert_eq!(two_readings("2026-08-08", "08/08/2026"), None);
        assert_eq!(two_readings("2026-08-06", "06/08/2026, so 6 August 2026"), None);
    }

    #[test]
    fn one_wrong_digit_in_an_account_is_found() {
        assert_eq!(wrong_account("ES91 2100 0418 4502 0005 1332"), None);
        assert!(wrong_account("ES91 2100 0418 4502 0005 1323").is_some());
        assert_eq!(wrong_account("Ruiz, 385,00"), None);
    }

    #[test]
    fn a_new_receiver_stands_out() {
        let before = "Ana <ana@example.org>, eva@example.org";
        assert_eq!(new_address(before, "ANA@example.org"), None);
        assert_eq!(new_address(before, "Eva without an address, me @ home"), None);
        let odd = new_address(before, "ana@example.org, va@example.org,").unwrap();
        assert_eq!(odd, "This address was not here before: va@example.org");
    }

    #[test]
    fn a_sum_is_checked_to_the_cent() {
        assert_eq!(wrong_sum(&["100.00", "21.00"], "121,00 €"), None);
        assert_eq!(wrong_sum(&["100.00", "21.00"], "121.01"), None);
        assert_eq!(wrong_sum(&["100", "21"], "112").unwrap(), "The parts come to 121.00");
        assert_eq!(wrong_sum(&["100", "?"], "112"), None);
    }

    #[test]
    fn somebody_with_a_new_account_stands_out() {
        let before = [
            row(&["Muebles Pino", "930.10", "ES45 0081 0550 6000 0117 2239", "paid"]),
            row(&["Taller Ruiz", "385.00", "ES91 0182 2370 4202 0154 8811", "paid"]),
        ];
        let new = |name, account| other_account(&before, &row(&[name, "5.00", account, "paid"]));
        let (column, why) = new("Muebles Pino", "ES92 4402 6859 9528 9078 6666").unwrap();
        assert_eq!(column, 2);
        assert_eq!(
            why,
            "Another account than before. Until now, Muebles Pino had ES45 0081 0550 6000 0117 2239"
        );
        assert_eq!(new("Muebles Pino", "ES4500810550600001172239"), None);
        assert_eq!(new("Somebody new", "ES92 4402 6859 9528 9078 6666"), None);
    }
}
