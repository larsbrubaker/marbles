//! What is kept from one time to the next, as the browser keeps it: the levels finished and the
//! best times, a ghost for each course, and whether they want the music. Each is a small file of
//! text in a folder of the player's own.

use std::fs;
use std::path::PathBuf;

use marbles::ghost::Trail;
use marbles::mode::Mode;
use marbles::record::Record;
use marbles::run::Session;

pub struct Keeper {
    /// None where there is no such folder: then it all lasts until the window shuts.
    dir: Option<PathBuf>,
    /// The record as it was last read or written.
    record: Record,
    music: bool,
}

impl Keeper {
    /// Gives `session` what was kept in `dir`.
    pub fn new(dir: Option<PathBuf>, session: &mut Session) -> Keeper {
        let mut keeper = Keeper {
            dir,
            record: Record::default(),
            music: true,
        };
        keeper.record = Record::read(&keeper.read("record").unwrap_or_default());
        keeper.music = keeper.read("music").as_deref() != Some("off");
        session.record = keeper.record.clone();
        session.music = Some(keeper.music);
        keeper
    }

    /// The player's own folder for it.
    pub fn folder() -> Option<PathBuf> {
        Some(dirs::data_dir()?.join("marbles"))
    }

    /// Once a frame: fetches the ghost of a course when it is come to, and keeps a new best run
    /// and whether there is music.
    pub fn look(&mut self, session: &mut Session) {
        if let Some((of, trail)) = session.new_ghost() {
            // Another window may have kept a better one.
            let kept = self.ghost(of);
            if kept.is_none_or(|k| trail.took < k.took) {
                self.write(&ghosts(of), &trail.text());
            }
        }
        if let Some(of) = session.wants_ghost() {
            session.give_ghost(self.ghost(of));
        }
        if let Some(on) = session.music.filter(|on| *on != self.music) {
            self.music = on;
            self.write("music", if on { "on" } else { "off" });
        }
    }

    /// Keeps the levels finished and the best times.
    pub fn save(&mut self, session: &mut Session) {
        if session.record == self.record {
            return;
        }
        // Another window may have written since this one last did.
        let kept = Record::read(&self.read("record").unwrap_or_default());
        let all = session.record.onto(&kept, &self.record);
        self.write("record", &all.text());
        session.record = all.clone();
        self.record = all;
    }

    fn ghost(&self, of: Mode) -> Option<Trail> {
        Trail::read(&self.read(&ghosts(of))?)
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.dir.as_ref()?.join(format!("{name}.txt"))).ok()
    }

    /// Whole or not at all: it is written beside the old one, and then takes its place.
    fn write(&self, name: &str, text: &str) {
        let Some(dir) = &self.dir else { return };
        let (new, at) = (
            dir.join(format!("{name}.{}.new", std::process::id())),
            dir.join(format!("{name}.txt")),
        );
        let done = fs::create_dir_all(dir)
            .and_then(|()| fs::write(&new, text))
            .and_then(|()| fs::rename(&new, &at));
        if let Err(why) = done {
            eprintln!("marbles: could not keep {}: {why}", at.display());
        }
    }
}

/// A course's ghost, by the course's name in letters every system has in a file's.
fn ghosts(of: Mode) -> String {
    let plain = |c: char| match c {
        c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
        _ => '-',
    };
    format!(
        "ghost-{}",
        of.kept_as().chars().map(plain).collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use marbles::run::Action;
    use std::collections::HashSet;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("marbles-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_first_game_has_music_and_what_it_leaves_is_there_the_next_time() {
        let dir = folder("keep");
        let mut one = Session::new();
        let mut keeper = Keeper::new(Some(dir.clone()), &mut one);
        assert_eq!((one.music, &one.record), (Some(true), &Record::default()));
        assert!(!dir.exists(), "nothing to keep yet");
        one.act(Action::Music);
        one.record = Record::read("0 3 1 900 Timber Run\n");
        keeper.look(&mut one);
        keeper.save(&mut one);

        let mut two = Session::new();
        Keeper::new(Some(dir.clone()), &mut two);
        assert_eq!((two.music, &two.record), (Some(false), &one.record));
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 2, "no half-written file stays: {left:?}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn two_windows_keep_what_each_did() {
        let dir = folder("two");
        let (mut one, mut two) = (Session::new(), Session::new());
        let mut first = Keeper::new(Some(dir.clone()), &mut one);
        let mut second = Keeper::new(Some(dir.clone()), &mut two);
        one.record = Record::read("0 1 1 900 Timber Run\n");
        two.record = Record::read("0 2 1 800 Timber Run\n0 1 0 0 Tin Works\n");
        first.save(&mut one);
        second.save(&mut two);
        let both = "0 3 2 800 Timber Run\n0 1 0 0 Tin Works\n";
        assert_eq!(two.record, Record::read(both));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn with_no_folder_the_game_goes_on() {
        let mut s = Session::new();
        let mut keeper = Keeper::new(None, &mut s);
        s.act(Action::Music);
        s.record = Record::read("0 1 1 900 Timber Run\n");
        keeper.look(&mut s);
        keeper.save(&mut s);
        assert_eq!(s.music, Some(false));
    }

    #[test]
    fn every_course_has_a_ghost_file_of_its_own() {
        let mut seen = HashSet::new();
        let mut names = HashSet::new();
        for mode in (0..200).filter_map(Mode::of) {
            if names.insert(mode.kept_as()) {
                assert!(seen.insert(ghosts(mode)), "{}", ghosts(mode));
            }
        }
        assert!(seen.len() > 50);
    }
}
