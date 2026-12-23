//! Pure transitions for one packed atomic slot. Extracted by verification/check.sh.

pub const FREE: u32 = 0;
pub const QUEUED: u32 = 1;
pub const RUNNING: u32 = 2;
pub const STOPPING: u32 = 3;
pub const DETACHED: u32 = 4;
pub const STOPPED: u32 = 5;
pub const COMPLETE: u32 = 6;

#[derive(Clone, Copy)]
pub enum Event {
    Start,
    Cancel,
    Release,
    Finish,
    Stop,
}

pub fn generation(word: u32) -> u32 {
    word / 8
}

pub fn phase(word: u32) -> u32 {
    word % 8
}

// Retire an exhausted slot rather than reissue an identity still in transit.
pub fn reserve(word: u32) -> Option<u32> {
    if phase(word) == FREE && generation(word) < u32::MAX / 8 {
        Some(word + 8 + QUEUED)
    } else {
        None
    }
}

// Release is the owner's drop. Finish and Stop are worker acknowledgements,
// issued only after the last use of the workspace. A detached worker is its
// slot's sole remaining owner. Unchanged words mean the event was rejected.
pub fn transition(word: u32, expected: u32, event: Event) -> u32 {
    if generation(word) != expected {
        return word;
    }
    let current = phase(word);
    let next = match event {
        Event::Start => match current {
            QUEUED => RUNNING,
            _ => current,
        },
        Event::Cancel => match current {
            QUEUED | COMPLETE => STOPPED,
            RUNNING => STOPPING,
            _ => current,
        },
        Event::Release => match current {
            RUNNING | STOPPING => DETACHED,
            QUEUED | STOPPED | COMPLETE => FREE,
            _ => current,
        },
        Event::Finish => match current {
            RUNNING => COMPLETE,
            STOPPING => STOPPED,
            DETACHED => FREE,
            _ => current,
        },
        Event::Stop => match current {
            QUEUED | RUNNING | STOPPING => STOPPED,
            DETACHED => FREE,
            _ => current,
        },
    };
    word - current + next
}
