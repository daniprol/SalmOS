//! Which letters of a conversation are meant. A conversation can have letters in several folders, and in the
//! list of one of them the person sees and means only a part.

use os_core::mail::MailPlace;

use super::Item;
use crate::mail::store::marks::Spot;
use crate::mail::store::shelves::bit;

/// Where the letters are that are meant.
pub struct Scope {
    /// Only these folders, because the person looks at them. `None` for the usual ones of a change.
    only: Option<Only>,
    /// The kinds of folders that the list shows.
    shown: i64,
    /// The person wrote the whole conversation.
    pub is_only_own: bool,
}

#[derive(Clone, Copy)]
enum Only {
    Kind(i64),
    Folder(i64),
}

impl Only {
    fn has(self, spot: &Spot) -> bool {
        match self {
            Only::Kind(kind) => spot.bit & kind != 0,
            Only::Folder(folder) => spot.folder == folder,
        }
    }
}

impl Scope {
    /// Also takes out the letters that the list doesn't show: those in the trash and in spam, or all
    /// others when it is one of these lists.
    pub fn of(items: &mut Vec<Item>, place: Option<MailPlace>, has_labels: bool) -> Scope {
        let is_only_own = items.iter().all(|item| item.is_own);
        let all = Scope { only: None, shown: !0, is_only_own };
        let spots = || items.iter().flat_map(|item| &item.spots);
        // A folder with a role is the list with this name.
        let kind = |place| match place {
            MailPlace::Spam => bit::SPAM,
            MailPlace::Trash => bit::TRASH,
            // With labels, the archive is what has no other label.
            MailPlace::Archive if !has_labels => bit::ARCHIVE,
            MailPlace::Folder(id) => {
                spots().find(|spot| spot.folder == id).map_or(0, |spot| spot.bit)
            }
            _ => 0,
        };
        let Some(place) = place else { return all };
        let only = match (place, kind(place)) {
            (MailPlace::Folder(id), bit::OTHER) => Some(Only::Folder(id)),
            (_, kind @ (bit::SPAM | bit::TRASH | bit::ARCHIVE)) => Some(Only::Kind(kind)),
            _ => None,
        };
        let shown = match only {
            Some(Only::Kind(kind @ (bit::SPAM | bit::TRASH))) => kind,
            _ => bit::KEPT,
        };
        let is_shown = |item: &Item| item.spots.iter().any(|spot| spot.bit & shown != 0);
        // The conversation can be somewhere else in the meantime.
        if !items.iter().any(is_shown) {
            return all;
        }
        items.retain(is_shown);
        let is_there = |only: &Only| items.iter().flat_map(|it| &it.spots).any(|it| only.has(it));
        Scope { only: only.filter(is_there), shown, is_only_own }
    }

    /// Whether the person looks at one folder and means only what is there.
    pub fn is_narrow(&self) -> bool {
        self.only.is_some()
    }

    /// The letter is meant at this spot: in the folder that the person looks at, or else in one of the
    /// `usual` kinds.
    pub fn has(&self, spot: &Spot, usual: i64) -> bool {
        self.only.map_or(spot.bit & usual != 0, |only| only.has(spot))
    }

    /// Whether a letter at this spot goes to the archive. A label is not taken away for that, and what is
    /// there already stays.
    pub fn goes_to_archive(&self, spot: &Spot, has_labels: bool) -> bool {
        match self.only {
            Some(Only::Folder(_)) if has_labels => spot.bit == bit::INBOX,
            Some(Only::Kind(bit::ARCHIVE)) => spot.bit == bit::INBOX,
            _ => self.has(spot, bit::INBOX),
        }
    }

    /// The list shows the letter because it is at this spot, and it is of one of these `kinds`.
    pub fn shows(&self, spot: &Spot, kinds: i64) -> bool {
        spot.bit & self.shown & kinds != 0
    }
}
