//! The lines of a server that have a number instead of a name: what it can do, who is in a channel,
//! and why something did not work.

use os_core::ui::ChatKind;
use os_core::{Command, IrcLine, fill, to_translate, tr, tr_with};

use super::letters::read;
use super::model::{Model, Spot};

/// Why something did not work. `{name}` is the channel or the person that it was about.
const PROBLEMS: [(u16, &str); 14] = [
    (401, to_translate("Nobody here has the nick {name}")),
    (403, to_translate("There is no channel {name}")),
    (404, to_translate("You can't write in {name}. It may be only for people with a voice")),
    (405, to_translate("You are in too many channels to go to {name}")),
    (406, to_translate("Nobody here has had the nick {name}")),
    (432, to_translate("{name} can't be a nick here")),
    (433, to_translate("Somebody else has the nick {name}")),
    (442, to_translate("You are not in {name}")),
    (471, to_translate("{name} is full")),
    (473, to_translate("{name} is only for people who were invited")),
    (474, to_translate("{name} does not let you in")),
    (475, to_translate("{name} needs a password. Write /join {name} and the password")),
    (477, to_translate("{name} is only for people with an account on this network")),
    (482, to_translate("Only operators of {name} can do that")),
];

impl Model {
    pub fn hear_number(
        &mut self,
        place: usize,
        number: u16,
        line: &IrcLine,
        at_ms: u64,
    ) -> Vec<Command> {
        let about = line.param(1).to_string();
        let room = self.places[place].find(&about);
        let it = &mut self.places[place];
        match number {
            1 => it.nick = line.param(0).into(),
            5 => {
                let words = line.params.iter().skip(1);
                words.for_each(|word| it.traits.learn(word));
            }
            // The topic, who set it and when.
            332 => {
                if let Some(room) = room {
                    it.rooms[room].topic = read(line.last()).0;
                }
            }
            331 | 333 | 328 | 329 => {}
            353 => {
                let Some(room) = it.find(line.param(2)) else { return Vec::new() };
                let names = line.last().split(' ').filter(|name| !name.is_empty());
                let names: Vec<_> = names.map(|name| it.traits.person(name)).collect();
                it.rooms[room].names.get_or_insert_default().extend(names);
            }
            366 => {
                if let Some(room) = room
                    && let Some(mut names) = it.rooms[room].names.take()
                {
                    it.traits.sort(&mut names);
                    it.rooms[room].people = names;
                }
            }
            321 => it.finding.begin(),
            322 => it.finding.add(&about, line.param(2), &read(line.last()).0),
            323 => it.finding.end(),
            // The end of a list, or what the server says about itself all the time.
            254 => it.channels = about.parse().unwrap_or_default(),
            2..=4
            | 221
            | 250..=253
            | 255
            | 265
            | 266
            | 315
            | 318
            | 352
            | 354
            | 368
            | 369
            | 375
            | 376
            | 422
            | 900
            | 903 => {}
            372 => self.note_plain(
                Spot { place, room: 0 },
                at_ms,
                line.last().trim_start_matches("- "),
            ),
            301 => {
                let away = tr_with(
                    "{who} is away: {reason}",
                    &[("who", &about), ("reason", &line.last())],
                );
                let spot = room.map_or(self.here(place), |room| Spot { place, room });
                self.note_plain(spot, at_ms, &away);
            }
            305 => self.note_plain(self.here(place), at_ms, tr("You are back")),
            306 => self.note_plain(self.here(place), at_ms, tr("You are away now")),
            311..=313 | 317 | 319 | 330 | 338 | 378 | 671 | 307 | 308 | 310 | 320 => {
                let text = about_person(number, line);
                self.note_plain(self.here(place), at_ms, &text);
            }
            324 | 341 | 367 | 346 | 348 => {
                let text = line.params[1..].join(" ");
                self.note_plain(self.here(place), at_ms, &text);
            }
            // It sends the person to another channel instead.
            470 => {
                let fold = it.traits.fold(line.param(2));
                it.asked.insert(fold);
            }
            400..=599 | 902 | 904..=908 => self.hear_problem(place, number, line, at_ms),
            _ => {
                let text = line.params.get(1..).unwrap_or_default().join(" ");
                self.note_plain(Spot { place, room: 0 }, at_ms, &text);
            }
        }
        Vec::new()
    }

    fn note_plain(&mut self, spot: Spot, at_ms: u64, text: &str) {
        let (text, _) = read(text);
        self.note(spot, at_ms, ChatKind::News, text);
    }

    fn hear_problem(&mut self, place: usize, number: u16, line: &IrcLine, at_ms: u64) {
        let about = line.param(1);
        let it = &mut self.places[place];
        let folded = it.traits.fold(about);
        let was_asked = it.asked.remove(&folded);
        let room = it.find(about).filter(|_| !was_asked);
        if number == 475 {
            it.keys.remove(&folded);
        }
        let known = PROBLEMS.iter().find(|(known, _)| *known == number);
        let text = match known {
            Some((_, text)) => fill(tr(text), &[("name", &about)]),
            None => {
                let about = &line.params[1.min(line.params.len())..];
                read(&about.join(": ")).0
            }
        };
        let spot = room.map_or(self.here(place), |room| Spot { place, room });
        self.note(spot, at_ms, ChatKind::Problem, text);
    }
}

/// One line of the answer to `/whois`.
fn about_person(number: u16, line: &IrcLine) -> String {
    let who = line.param(1);
    match number {
        311 => format!("{who}: {} ({}@{})", line.last(), line.param(2), line.param(3)),
        319 => tr_with("{who} is in {channels}", &[("who", &who), ("channels", &line.last())]),
        330 => tr_with(
            "{who} is signed in as {account}",
            &[("who", &who), ("account", &line.param(2))],
        ),
        317 => {
            let minutes = line.param(2).parse::<u64>().unwrap_or_default() / 60;
            tr_with(
                "{who} has said nothing for {minutes} minutes",
                &[("who", &who), ("minutes", &minutes)],
            )
        }
        _ => format!("{who}: {}", line.params.get(2..).unwrap_or_default().join(" ")),
    }
}
