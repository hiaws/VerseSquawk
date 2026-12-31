//! How a state looks inside its seal: binary, because every byte goes to everybody. The order of the
//! fields and of the names in the lists is the format, so a change needs a new version of the
//! protocol. Only at the end something can be added: older versions do not look at it, and what they send has
//! nothing but zeros there. See docs/MESSAGES.md.
use crate::codes::Key;
use crate::shard::MARK;
use crate::model::{Activity, Alert, Beacon, Call, Condition, Craft, Intent, Mode, Role, Status, System};

const NONE: u8 = u8::MAX;
const STATUS: [Status; 11] = [Status::OnFoot, Status::Eva, Status::Seated, Status::Driving, Status::Landed, Status::Flying, Status::Quantum, Status::Downed, Status::Dead, Status::NotInGame, Status::NoSignal];
const ROLES: [Role; 3] = [Role::Pilot, Role::Gunner, Role::Crew];
const ALERTS: [Alert; 3] = [Alert::Missile, Alert::Fire, Alert::Damage];
const MODES: [Mode; 3] = [Mode::Nav, Mode::Scm, Mode::Stealth];
const SYSTEMS: [System; 7] = [System::Power, System::Weapons, System::Thrusters, System::Shields, System::Cooling, System::Quantum, System::Radar];
const FACES: usize = 6;

/// The sender on All stations: their temporary id there, and its signature under who they are here. See
/// `Session::vouch`. Without the signature it would only be a claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Also {
    pub id: Key,
    pub proof: [u8; 64],
}

pub const ALSO: usize = 32 + 64;
/// The most that `write` makes of a beacon with everything in it, and of one without a condition. Both
/// without an `Also`.
pub const FULL: usize = 1 + 49 + 33 + 65 + 129 + 1 + 1 + 3 + 1 + 1 + 1 + FACES + 2 + 1 + 2 + 2 + 1 + 65 + 4 + LATE;
pub const PLAIN: usize = 1 + 49 + 33 + 65 + 129 + 1 + 1 + LATE;
/// The same with nothing but the handle.
pub const HANDLE: usize = 1 + 1 + 33 + 1 + 1 + 1 + 1 + LATE;
/// What was added at the end after 0.7.0: the status that the player sets, and the mark of the shard.
const LATE: usize = 2 + MARK;

struct Writer(Vec<u8>);

impl Writer {
    fn text(&mut self, text: &str) {
        self.0.push(text.len().min(255) as u8);
        self.0.extend(text.bytes().take(255));
    }

    fn one<T: PartialEq>(&mut self, value: Option<T>, all: &[T]) {
        self.0.push(value.and_then(|value| all.iter().position(|one| *one == value)).map_or(NONE, |at| at as u8));
    }

    /// Zero is nothing here, as in a message from before this was there.
    fn late<T: PartialEq>(&mut self, value: Option<T>, all: &[T]) {
        self.0.push(value.and_then(|value| all.iter().position(|one| *one == value)).map_or(0, |at| at as u8 + 1));
    }

    fn percent(&mut self, value: Option<u8>) {
        self.0.push(value.map_or(NONE, |value| value.min(100)));
    }

    fn count(&mut self, value: Option<u16>) {
        self.0.extend(value.map_or(u16::MAX, |value| value.min(u16::MAX - 1)).to_be_bytes());
    }

    fn condition(&mut self, condition: Option<&Condition>) {
        self.0.push(condition.is_some().into());
        let Some(condition) = condition else { return };
        self.percent(condition.hp);
        self.one(condition.role, &ROLES);
        self.one(condition.alert, &ALERTS);
        self.0.push(condition.craft.is_some().into());
        let Some(craft) = &condition.craft else { return };
        self.percent(craft.hull);
        self.0.push(craft.shields.len().min(FACES) as u8);
        (0..FACES).for_each(|face| self.percent(craft.shields.get(face).copied()));
        self.percent(craft.hydrogen);
        self.percent(craft.quantum);
        self.one(craft.mode, &MODES);
        self.count(craft.decoys);
        self.count(craft.noise);
        self.0.push(SYSTEMS.iter().enumerate().filter(|(_, system)| craft.warnings.contains(system)).map(|(at, _)| 1 << at).sum());
        self.text(craft.destination.as_deref().unwrap_or_default());
        self.0.extend(craft.eta_s.unwrap_or(u32::MAX).to_be_bytes());
    }
}

/// `also` is for those who may know that it is them. The beacon has to be tidied, else a text can be cut in the middle of a letter.
pub fn write(beacon: &Beacon, also: Option<&Also>) -> Vec<u8> {
    let mut to = Writer(Vec::with_capacity(FULL));
    to.0.push(also.is_some().into());
    if let Some(Also { id, proof }) = also { to.0.extend(id.iter().chain(proof)) }
    to.text(&beacon.callsign);
    for text in [&beacon.handle, &beacon.ship, &beacon.place] {
        to.text(text.as_deref().unwrap_or_default());
    }
    to.one(beacon.status, &STATUS);
    to.condition(beacon.condition.as_ref());
    let Intent { call, activity } = beacon.intent.unwrap_or_default();
    to.late(call, &Call::ALL);
    to.late(activity, &Activity::ALL);
    to.0.extend(beacon.shard.unwrap_or_default());
    to.0
}
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (byte, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*byte)
    }

    fn part<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (part, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*part)
    }

    fn text(&mut self) -> Option<Option<String>> {
        let length = self.byte()? as usize;
        let (text, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(Some(std::str::from_utf8(text).ok()?.to_string()).filter(|text| !text.is_empty()))
    }

    /// What a newer version knows and this one does not is `unknown`.
    fn one<T: Copy>(&mut self, all: &[T], unknown: T) -> Option<Option<T>> {
        let at = self.byte()?;
        Some((at != NONE).then(|| all.get(at as usize).copied().unwrap_or(unknown)))
    }

    /// It is nothing if it is not there, or if only a newer version knows it.
    fn late<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        self.byte().and_then(|at| all.get(usize::from(at).checked_sub(1)?).copied())
    }

    fn percent(&mut self) -> Option<Option<u8>> {
        self.byte().map(|value| (value != NONE).then_some(value))
    }

    fn count(&mut self) -> Option<Option<u16>> {
        self.part().map(u16::from_be_bytes).map(|value| (value != u16::MAX).then_some(value))
    }
}

/// None if it cannot be read. What follows is only there to fill up, and is not looked at.
pub fn read(bytes: &[u8]) -> Option<(Beacon, Option<Also>)> {
    let mut from = Reader(bytes);
    let also = if from.byte()? != 0 { Some(Also { id: from.part()?, proof: from.part()? }) } else { None };
    let mut beacon = Beacon { callsign: from.text()?.unwrap_or_default(), handle: from.text()?, ship: from.text()?, place: from.text()?, status: from.one(&STATUS, Status::Unknown)?, condition: None, intent: None, shard: None, squad: None };
    if from.byte()? != 0 {
        let mut condition = Condition { hp: from.percent()?, role: from.one(&ROLES, Role::Unknown)?, alert: from.one(&ALERTS, Alert::Unknown)?, craft: None };
        if from.byte()? != 0 {
            let hull = from.percent()?;
            let faces = from.byte()? as usize;
            let shields = from.part::<FACES>()?.into_iter().take(faces).filter(|face| *face != NONE).collect();
            let (hydrogen, quantum, mode) = (from.percent()?, from.percent()?, from.one(&MODES, Mode::Unknown)?);
            let (decoys, noise, lit) = (from.count()?, from.count()?, from.byte()?);
            let warnings = SYSTEMS.iter().enumerate().filter(|(at, _)| lit & 1 << at != 0).map(|(_, system)| *system).collect();
            let destination = from.text()?;
            let eta_s = Some(u32::from_be_bytes(from.part()?)).filter(|eta| *eta != u32::MAX);
            condition.craft = Some(Craft { hull, shields, hydrogen, quantum, mode, decoys, noise, warnings, destination, eta_s });
        }
        beacon.condition = Some(condition);
    }
    beacon.intent = Some(Intent { call: from.late(&Call::ALL), activity: from.late(&Activity::ALL) });
    beacon.shard = from.part().filter(|mark| *mark != [0; MARK]);
    Some((beacon.tidied(), also))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{MAX_CALLSIGN_BYTES, MAX_HANDLE, MAX_PLACE, MAX_SHIP};

    /// As much as fits into a beacon.
    pub fn longest() -> Beacon {
        let wide = |bytes: usize| "\u{10480}".repeat(bytes / 4);
        let craft = Craft {
            hull: Some(100), shields: vec![100; 6], hydrogen: Some(1), quantum: Some(0), mode: Some(Mode::Stealth), decoys: Some(65_534), noise: Some(0),
            warnings: SYSTEMS.to_vec(), destination: Some(wide(MAX_SHIP)), eta_s: Some(86_400),
        };
        Beacon {
            callsign: wide(MAX_CALLSIGN_BYTES), handle: Some(wide(MAX_HANDLE)), ship: Some(wide(MAX_SHIP)), place: Some(wide(MAX_PLACE)), status: Some(Status::NoSignal),
            condition: Some(Condition { hp: Some(100), role: Some(Role::Crew), alert: Some(Alert::Damage), craft: Some(craft) }),
            intent: Some(Intent { call: Some(Call::Busy), activity: Some(Activity::Roleplay) }),
            shard: Some([9; MARK]),
            squad: None, // it is outside of this, see `Message::write`
        }
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        let (long, also) = (longest(), Also { id: [7; 32], proof: [8; 64] });
        assert_eq!(long.clone().tidied(), long);
        let bytes = write(&long, Some(&also));
        assert_eq!((bytes.len(), read(&bytes)), (FULL + ALSO, Some((long.clone(), Some(also.clone())))));
        let plain = Beacon { condition: None, ..long.clone() };
        assert_eq!(write(&plain, Some(&also)).len(), PLAIN + ALSO);
        let handle = Beacon { handle: long.handle.clone(), ..Beacon::default() };
        assert_eq!(write(&handle, None).len(), HANDLE);
        for beacon in [plain, handle, Beacon::default(), Beacon { condition: Some(Condition::default()), ..Beacon::default() }, Beacon { condition: Some(Condition { craft: Some(Craft::default()), ..Condition::default() }), ..Beacon::default() }] {
            let filled = [write(&beacon, None), vec![0; 40]].concat();
            assert_eq!(read(&filled), Some((beacon, None)));
        }
    }

    #[test]
    fn a_status_from_another_version_is_left_out() {
        let full = longest();
        let bytes = write(&full, None);
        let old = Beacon { intent: None, shard: None, ..full.clone() };
        // Up to 0.7.0 nothing or zeros are there, and a newer version may have words of its own.
        for end in [vec![], vec![0; 9], vec![0, 0], vec![200, 99]] {
            assert_eq!(read(&[&bytes[..bytes.len() - LATE], &end].concat()), Some((old.clone(), None)));
        }
        let half = Beacon { intent: Some(Intent { call: Some(Call::Lfg), activity: None }), ..Beacon::default() };
        assert_eq!(read(&write(&half, None)), Some((half, None)));
        assert!(Call::ALL.iter().enumerate().all(|(at, call)| *call as usize == at) && Activity::ALL.iter().enumerate().all(|(at, what)| *what as usize == at));
    }

    #[test]
    fn a_broken_one_does_no_harm() {
        let bytes = write(&longest(), None);
        (0..bytes.len() - LATE).for_each(|end| assert_eq!(read(&bytes[..end]), None, "{end}"));
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] = other[at].wrapping_add(200);
            let _ = read(&other);
        }
    }
}
