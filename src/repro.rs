//! A failing run, small enough to keep in a file.
//!
//! [`crate::shrink`] cuts a failing run's schedule down to the faults the failure could not do
//! without, and hands back a [`Reduction`] that dies with the process that made it: it carries no
//! seed — the seed is closed over by the predicate — and it has no written form of its own. This
//! module is that written form, and it puts the seed back.
//!
//! A [`Repro`] is the four things a later run needs and nothing more: the **system** to run, the
//! **seed**, the **faults** it is put through, and the **failure to expect** out the other end. A
//! sweep finds a seed, a reduction cuts its schedule down, and what is left is a few hundred bytes
//! that can be committed as a fixture and handed to a run months later.
//!
//! The system is named because nothing else in the file says it. A seed, a schedule and a failure
//! are all things any system has, so a file naming only those would be run against whichever system
//! the reader happened to think of — and a repro of one system run against another fails to
//! reproduce, which reads as the bug having gone away rather than as the wrong code having run.
//!
//! # Whose system it is
//!
//! A [`Repro`] is of one of chronoloop's own systems unless told otherwise. `Repro<S>` is of a
//! system named by `S`, which is any type that writes its name with [`Display`](fmt::Display) and
//! reads it back with [`FromStr`]. An enum of your own systems makes reading a file of anybody
//! else's an error; [`Name`](crate::world::Name) takes any name, and leaves comparing it to you.
//!
//! # It composes the forms that already exist
//!
//! ```text
//! chronoloop repro quorum seed 20260921
//! failed at step 14: round 3 lost quorum
//! chronoloop faults
//! partition on node 0 -> node 1 from 15.000000000s until 15.000000001s
//! ```
//!
//! The first line names the system and the seed. The second line is an [`Outcome`] in its own
//! written form. Everything from the third line on is a [`FaultSchedule`] in its own written form,
//! **header included** — and it is read back by handing that text to the schedule's own reader in
//! one piece. There is therefore no second implementation of the fault reader here, and the tail of
//! a repro file is a schedule file.
//!
//! The faults are the one part with no bound on its length, so they come last and the file reads
//! from the top down — the discipline [`crate::world`]'s encoding and [`crate::trace`]'s step line
//! already follow.
//!
//! # Every line it names is a line of this file
//!
//! A nested form counts its own lines: [`ParseScheduleError::BadFault`] calls the schedule's header
//! line 1, which in a repro is line 3. The line is shifted before it is reported, and the schedule's
//! two header failures become [`ParseReproError::BadSchedule`], which names the third line outright
//! — in a repro the text is not empty and the schedule's header is not the first line, so the
//! schedule's own wording would be wrong in both directions. Reported as the schedule counts them, a
//! person opening the file would be looking two lines above the one that is wrong.
//!
//! # A repro expects a failure
//!
//! [`Outcome::reproduces`] is `false` whenever either side held up, so a repro naming a run that
//! passed is one nothing could ever honour. [`Repro::new`] refuses it, the way
//! [`Reason::new`][crate::outcome::Reason::new] refuses an empty reason: settled where the value is
//! made rather than wherever it is later checked.
//!
//! [`Reduction`]: crate::shrink::Reduction

use core::fmt;
use core::str::FromStr;

use crate::digits::digits;
use crate::fault::{self, FaultSchedule, ParseFaultError, ParseScheduleError};
use crate::outcome::{Outcome, ParseOutcomeError};
use crate::systems::System;

/// What a written repro's first line opens with, before the system it names.
const HEADER: &str = "chronoloop repro ";

/// What stands between the system a repro's header names and its seed.
const SEED: &str = " seed ";

/// The line a repro's faults begin on, counting its header as line 1.
const SCHEDULE_AT: usize = 3;

/// Takes the first line off `text`, and hands back what follows it.
///
/// [`None`] means the text has run out, which is what tells a line that is missing from a line that
/// is empty. A line ends at `\n` or `\r\n`, as it does for [`str::lines`] and so for the schedule
/// read from what follows: a carriage return anywhere else stays in the line.
fn line(text: &str) -> Option<(&str, &str)> {
    if text.is_empty() {
        return None;
    }
    Some(match text.split_once('\n') {
        Some((line, rest)) => (line.strip_suffix('\r').unwrap_or(line), rest),
        None => (text, ""),
    })
}

/// Returned when a repro could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReproError {
    /// The run held up, so there is no failure to reproduce.
    HeldUp,
    /// The system writes a name that a repro's header could not be read back with.
    BadSystemName {
        /// The name it writes, which is empty or holds a line ending.
        name: String,
    },
}

impl fmt::Display for ReproError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HeldUp => write!(
                f,
                "a repro names the failure to expect, and this run held up"
            ),
            Self::BadSystemName { name } => write!(
                f,
                "a repro names its system on one line, which {name:?} cannot be"
            ),
        }
    }
}

impl std::error::Error for ReproError {}

/// Whether `expected` is a failure a later run could be held to.
fn reproducible(expected: &Outcome) -> Result<(), ReproError> {
    match expected {
        Outcome::Pass => Err(ReproError::HeldUp),
        Outcome::Fail { .. } => Ok(()),
    }
}

/// Whether `name` could stand in a repro's header, which is one line with something in it.
///
/// Asked where a repro is made and where one is read, so a header holding a name no repro is ever
/// written with is not a header.
fn names_a_system(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\n', '\r'])
}

/// A failing run, small enough to keep in a file.
///
/// ```
/// use chronoloop::fault::FaultSchedule;
/// use chronoloop::outcome::{Outcome, Reason};
/// use chronoloop::repro::Repro;
/// use chronoloop::systems::System;
///
/// let faults: FaultSchedule =
///     "chronoloop faults\n\
///      partition on node 0 -> node 1 from 15.000000000s until 15.000000001s\n"
///         .parse()?;
/// let repro = Repro::new(
///     System::Quorum,
///     20_260_921,
///     faults,
///     Outcome::Fail { reason: Reason::new("round 3 lost quorum")?, step: 14 },
/// )?;
///
/// assert_eq!(
///     repro.to_string(),
///     "chronoloop repro quorum seed 20260921\n\
///      failed at step 14: round 3 lost quorum\n\
///      chronoloop faults\n\
///      partition on node 0 -> node 1 from 15.000000000s until 15.000000001s\n"
/// );
/// assert_eq!(repro.to_string().parse(), Ok(repro));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repro<S = System> {
    system: S,
    seed: u64,
    faults: FaultSchedule,
    expected: Outcome,
}

impl<S: fmt::Display> Repro<S> {
    /// Creates a repro of `system`'s run of `seed` under `faults`, expecting `expected`.
    ///
    /// # Errors
    ///
    /// Returns [`ReproError::HeldUp`] if `expected` is a run that held up: a repro exists to be
    /// reproduced, and [`Outcome::reproduces`] answers `false` for a pass on either side, so such a
    /// repro is one no later run could ever be said to honour. Returns
    /// [`ReproError::BadSystemName`] if the name `system` writes is empty or holds a line ending,
    /// since the header it goes in is one line.
    pub fn new(
        system: S,
        seed: u64,
        faults: FaultSchedule,
        expected: Outcome,
    ) -> Result<Self, ReproError> {
        reproducible(&expected)?;
        let name = system.to_string();
        if !names_a_system(&name) {
            return Err(ReproError::BadSystemName { name });
        }
        Ok(Self {
            system,
            seed,
            faults,
            expected,
        })
    }
}

impl<S> Repro<S> {
    /// Returns the system the run is of, which is what a later run has to run again.
    pub fn system(&self) -> &S {
        &self.system
    }

    /// Returns the seed the run is of.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns the faults the run is put through.
    pub fn faults(&self) -> &FaultSchedule {
        &self.faults
    }

    /// Returns the failure a later run is expected to produce.
    ///
    /// This is what [`Outcome::reproduces`] takes, which is how the run is held to it.
    pub fn expected(&self) -> &Outcome {
        &self.expected
    }
}

impl<S: fmt::Display> fmt::Display for Repro<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{HEADER}{}{SEED}{}", self.system, self.seed)?;
        writeln!(f, "{}", self.expected)?;
        // A schedule writes its own header and ends every line it writes.
        write!(f, "{}", self.faults)
    }
}

/// Returned when a repro could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseReproError {
    /// The text is empty, so it carries no header.
    MissingHeader,
    /// The first line is not a repro's header.
    BadHeader,
    /// The first line names a system that whoever is reading does not have.
    UnknownSystem {
        /// The name it gives.
        name: String,
    },
    /// The second line is not a failure to expect.
    BadFailure {
        /// What was wrong with it.
        source: ParseOutcomeError,
    },
    /// The first two lines read, and no repro can be made of what they say.
    Refused {
        /// Why it was turned away.
        source: ReproError,
    },
    /// The third line does not open the faults.
    BadSchedule,
    /// A fault could not be read.
    BadFault {
        /// Which line of the repro it was, counting the header as line 1.
        line: usize,
        /// What was wrong with it.
        source: ParseFaultError,
    },
}

impl fmt::Display for ParseReproError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHeader => write!(f, "a repro is empty and names no seed"),
            Self::BadHeader => {
                write!(
                    f,
                    "expected a first line reading \"{HEADER}<system>{SEED}<seed>\""
                )
            }
            Self::UnknownSystem { name } => {
                write!(f, "line 1: no system known here is called {name:?}")
            }
            Self::BadFailure { source } => write!(f, "line 2: {source}"),
            // Each is told at the line that says what it is about.
            Self::Refused { source } => {
                let line = match source {
                    ReproError::BadSystemName { .. } => 1,
                    ReproError::HeldUp => 2,
                };
                write!(f, "line {line}: {source}")
            }
            Self::BadSchedule => {
                write!(f, "expected a third line reading \"{}\"", fault::HEADER)
            }
            Self::BadFault { line, source } => write!(f, "line {line}: {source}"),
        }
    }
}

impl std::error::Error for ParseReproError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MissingHeader
            | Self::BadHeader
            | Self::UnknownSystem { .. }
            | Self::BadSchedule => None,
            Self::BadFailure { source } => Some(source),
            Self::Refused { source } => Some(source),
            Self::BadFault { source, .. } => Some(source),
        }
    }
}

/// A schedule's complaint, told in the lines of the repro it was nested in.
fn nested(error: ParseScheduleError) -> ParseReproError {
    match error {
        // Neither is what went wrong here: a repro holding this text is not empty, and the line the
        // schedule calls its first is this file's third.
        ParseScheduleError::MissingHeader | ParseScheduleError::BadHeader => {
            ParseReproError::BadSchedule
        }
        ParseScheduleError::BadFault { line, source } => ParseReproError::BadFault {
            line: line + (SCHEDULE_AT - 1),
            source,
        },
    }
}

impl<S: fmt::Display + FromStr> FromStr for Repro<S> {
    type Err = ParseReproError;

    /// Reads a repro of a system `S` can name.
    ///
    /// What `S` made of a name it does not know is not kept: the name itself is, which is what a
    /// person holding the file has to go on.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (header, rest) = line(text).ok_or(ParseReproError::MissingHeader)?;
        // Split at the last of them: a system's name may hold the same words, and a seed cannot.
        let (name, seed) = header
            .strip_prefix(HEADER)
            .and_then(|named| named.rsplit_once(SEED))
            .and_then(|(name, seed)| Some((name, digits(seed)?)))
            .filter(|(name, _)| names_a_system(name))
            .ok_or(ParseReproError::BadHeader)?;
        let system = name.parse().map_err(|_| ParseReproError::UnknownSystem {
            name: name.to_owned(),
        })?;
        let (failure, faults) = line(rest).ok_or(ParseReproError::BadFailure {
            source: ParseOutcomeError::Malformed,
        })?;
        let expected: Outcome = failure
            .parse()
            .map_err(|source| ParseReproError::BadFailure { source })?;
        // `Self::new` settles this below. It is asked here as well so that a repro naming a run
        // that held up is reported at the line that says so, rather than after the faults beneath
        // it have been read and complained about first.
        reproducible(&expected).map_err(|source| ParseReproError::Refused { source })?;
        let faults: FaultSchedule = faults.parse().map_err(nested)?;
        Self::new(system, seed, faults, expected)
            .map_err(|source| ParseReproError::Refused { source })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::outcome::{ParseOutcomeError, Reason};
    use crate::systems::System;
    use crate::world::Name;

    /// The repro the recorded cases are written around.
    const REPRO: &str = "chronoloop repro quorum seed 20260921\n\
                         failed at step 14: round 3 lost quorum\n\
                         chronoloop faults\n\
                         partition on node 0 -> node 1 from 15.000000000s until 15.000000001s\n\
                         partition on node 0 -> node 2 from 15.000000000s until 15.000000001s\n";

    /// A schedule read back from the text it is written in, failing the test rather than returning.
    fn schedule(text: &str) -> FaultSchedule {
        text.parse()
            .unwrap_or_else(|e| panic!("a test schedule is a schedule: {e}"))
    }

    /// A failure of `text` at `step`, failing the test rather than returning an error.
    fn failed(text: &str, step: usize) -> Outcome {
        Outcome::Fail {
            reason: Reason::new(text).unwrap_or_else(|e| panic!("a test reason is a reason: {e}")),
            step,
        }
    }

    /// A repro, failing the test rather than returning an error no case expects.
    fn repro(seed: u64, faults: FaultSchedule, expected: Outcome) -> Repro {
        Repro::new(System::Quorum, seed, faults, expected)
            .unwrap_or_else(|e| panic!("a test repro is a repro: {e}"))
    }

    /// The repro `REPRO` is the written form of, built rather than read.
    fn recorded() -> Repro {
        repro(
            20_260_921,
            schedule(
                "chronoloop faults\n\
                 partition on node 0 -> node 1 from 15.000000000s until 15.000000001s\n\
                 partition on node 0 -> node 2 from 15.000000000s until 15.000000001s\n",
            ),
            failed("round 3 lost quorum", 14),
        )
    }

    #[test]
    fn a_repro_writes_the_form_it_documents() {
        // Pinned as a literal: the seed, the failure to expect, and then a fault schedule entire,
        // its own header included — so everything from the third line on is a schedule file.
        assert_eq!(recorded().to_string(), REPRO);
    }

    #[test]
    fn writing_a_repro_and_reading_it_back_gives_the_same_repro() {
        let written = recorded().to_string();
        assert_eq!(written.parse(), Ok(recorded()));
        assert_eq!(
            REPRO.parse(),
            Ok(recorded()),
            "and the pinned text is that text"
        );
    }

    #[test]
    fn a_repro_with_carriage_returns_reads_as_the_schedule_beneath_it_would() {
        // The schedule a repro's tail is read by takes a line ending of `\r\n` as it takes `\n`, so
        // the lines above it do too: a file saved with either ending is one repro, rather than one
        // whose faults read and whose header does not.
        assert_eq!(
            REPRO.replace('\n', "\r\n").parse(),
            Ok(recorded()),
            "every line ended with a carriage return"
        );
        // And only a carriage return a line ends with, as `str::lines` has it: one anywhere else
        // is text the form never writes.
        assert_eq!(
            REPRO.replacen(" seed", "\r seed", 1).parse::<Repro>(),
            Err(ParseReproError::BadHeader),
            "a carriage return inside the header"
        );
        assert!(
            REPRO
                .replacen(" lost quorum", "\r lost quorum", 1)
                .parse::<Repro>()
                .is_err(),
            "a carriage return inside the failure"
        );
    }

    #[test]
    fn a_repro_reads_back_as_the_system_it_names() {
        // The header is what says which system to run again, so a repro written of one system has
        // to come back naming that system and not whichever one the reader thinks of first.
        let reconciled = Repro::new(
            System::Reconciler,
            5,
            schedule(
                "chronoloop faults\n\
                 partition on node 0 -> node 1 from 5.000000000s until 10.000000000s\n",
            ),
            failed("lost data", 17),
        )
        .unwrap_or_else(|e| panic!("a test repro is a repro: {e}"));
        let written = reconciled.to_string();
        assert!(
            written.starts_with("chronoloop repro reconciler seed 5\n"),
            "{written}"
        );
        assert_eq!(written.parse(), Ok(reconciled));
        assert_ne!(
            written.parse::<Repro>().map(|read| *read.system()).ok(),
            Some(System::Quorum),
            "and not as the coordinator's"
        );
    }

    #[test]
    fn a_repro_names_any_system_that_can_write_and_read_its_name() {
        // `Name` stands in for a system of the caller's own. Each comes back whole, including one
        // that holds the very words the header puts between a name and a seed: the last of them is
        // the header's, since a seed is digits and cannot hold any.
        for name in ["web", "the web tier", "seed", "a seed 5", "a seed 5 seed 6"] {
            let system = Name::new(name).unwrap_or_else(|e| panic!("{name:?} is a name: {e}"));
            let written = Repro::new(system, 7, FaultSchedule::default(), failed("gone", 3))
                .unwrap_or_else(|e| panic!("{name:?} is a system's name: {e}"));

            assert_eq!(
                written.to_string(),
                format!(
                    "chronoloop repro {name} seed 7\n\
                     failed at step 3: gone\n\
                     chronoloop faults\n"
                )
            );
            let read: Repro<Name> = written
                .to_string()
                .parse()
                .unwrap_or_else(|e| panic!("{name:?} reads back: {e}"));
            assert_eq!(read, written, "{name:?}");
            assert_eq!((read.system().as_str(), read.seed()), (name, 7));
        }
    }

    #[test]
    fn a_system_whose_name_would_not_read_back_is_refused() {
        // Settled where a repro is made. A name of no words, or of two lines, writes a file whose
        // header is not one, and nobody would find out until the day they needed it.
        for name in ["", "two\nlines", "two\r\nlines", "ends in one\r"] {
            assert_eq!(
                Repro::new(
                    name.to_owned(),
                    7,
                    FaultSchedule::default(),
                    failed("gone", 3)
                ),
                Err(ReproError::BadSystemName {
                    name: name.to_owned()
                }),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_repro_of_a_run_that_held_up_is_refused() {
        // A repro exists to be reproduced, and `Outcome::reproduces` is false whenever either side
        // held up — so a repro expecting a pass is one nothing could ever honour. Settled where it
        // is made, not where it is checked.
        assert_eq!(
            Repro::new(System::Quorum, 7, FaultSchedule::default(), Outcome::Pass),
            Err(ReproError::HeldUp)
        );
        assert_eq!(
            "chronoloop repro quorum seed 7\npassed\nchronoloop faults\n".parse::<Repro>(),
            Err(ParseReproError::Refused {
                source: ReproError::HeldUp
            }),
            "and reading one runs the same rule rather than a second copy of it"
        );
    }

    #[test]
    fn a_repro_that_needed_no_faults_is_still_a_repro() {
        // The seed alone carries the failure. Three lines, and the third opens a schedule holding
        // nothing — which is what keeps the tail of the file a schedule whatever it says.
        let bare = repro(
            7,
            FaultSchedule::default(),
            failed("round 1 lost quorum", 0),
        );
        assert_eq!(
            bare.to_string(),
            "chronoloop repro quorum seed 7\n\
             failed at step 0: round 1 lost quorum\n\
             chronoloop faults\n"
        );
        assert_eq!(bare.to_string().parse(), Ok(bare));
    }

    #[test]
    fn a_repro_carries_what_a_run_needs() {
        let held = recorded();
        assert_eq!(held.system(), &System::Quorum);
        assert_eq!(held.seed(), 20_260_921);
        assert_eq!(held.faults().len(), 2);
        assert_eq!(held.expected(), &failed("round 3 lost quorum", 14));
    }

    #[test]
    fn reading_a_repro_rejects_text_it_could_not_have_written() {
        // Strict enough to accept only what `Display` writes, and every line it names is a line of
        // the repro file rather than of the schedule nested inside it.
        struct Case {
            name: &'static str,
            text: &'static str,
            want: ParseReproError,
        }
        let cases = [
            Case {
                name: "nothing at all",
                text: "",
                want: ParseReproError::MissingHeader,
            },
            Case {
                name: "a header naming no seed",
                text: "chronoloop repro\nfailed at step 0: gone\nchronoloop faults\n",
                want: ParseReproError::BadHeader,
            },
            Case {
                name: "the form from before a repro named its system",
                text: "chronoloop repro seed 7\nfailed at step 0: gone\nchronoloop faults\n",
                want: ParseReproError::BadHeader,
            },
            Case {
                name: "a header naming no system",
                text: "chronoloop repro  seed 7\nfailed at step 0: gone\nchronoloop faults\n",
                want: ParseReproError::BadHeader,
            },
            Case {
                name: "a signed seed, which a written repro never carries",
                text: "chronoloop repro quorum seed +7\nfailed at step 0: gone\nchronoloop faults\n",
                want: ParseReproError::BadHeader,
            },
            Case {
                name: "a seed that is not there",
                text: "chronoloop repro quorum seed \nfailed at step 0: gone\nchronoloop faults\n",
                want: ParseReproError::BadHeader,
            },
            Case {
                name: "another of the crate's files",
                text: "chronoloop trace seed 7\nfailed at step 0: gone\nchronoloop faults\n",
                want: ParseReproError::BadHeader,
            },
            Case {
                name: "a header and nothing after it",
                text: "chronoloop repro quorum seed 7\n",
                want: ParseReproError::BadFailure {
                    source: ParseOutcomeError::Malformed,
                },
            },
            Case {
                name: "a second line that is not a failure",
                text: "chronoloop repro quorum seed 7\nbroke somehow\nchronoloop faults\n",
                want: ParseReproError::BadFailure {
                    source: ParseOutcomeError::Malformed,
                },
            },
            Case {
                name: "a failure to expect and no faults under it",
                text: "chronoloop repro quorum seed 7\nfailed at step 0: gone\n",
                want: ParseReproError::BadSchedule,
            },
            Case {
                name: "a third line that does not open a schedule",
                text: "chronoloop repro quorum seed 7\nfailed at step 0: gone\nchronoloop trace seed 7\n",
                want: ParseReproError::BadSchedule,
            },
            Case {
                name: "a fault on the first line a fault can fall on",
                text: "chronoloop repro quorum seed 7\nfailed at step 0: gone\nchronoloop faults\nnot a fault\n",
                want: ParseReproError::BadFault {
                    line: 4,
                    source: ParseFaultError::Malformed,
                },
            },
            Case {
                name: "a fault one line further down, reported one line further down",
                text: "chronoloop repro quorum seed 7\nfailed at step 0: gone\nchronoloop faults\n\
                       partition on node 0 -> node 1 from 0.000000000s until forever\nnot a fault\n",
                want: ParseReproError::BadFault {
                    line: 5,
                    source: ParseFaultError::Malformed,
                },
            },
            Case {
                name: "a run that held up, reported above the faults rather than after them",
                text: "chronoloop repro quorum seed 7\npassed\nchronoloop faults\nnot a fault\n",
                want: ParseReproError::Refused {
                    source: ReproError::HeldUp,
                },
            },
        ];
        for case in cases {
            assert_eq!(case.text.parse::<Repro>(), Err(case.want), "{}", case.name);
        }
    }

    #[test]
    fn a_system_the_reader_does_not_have_is_refused_by_its_whole_name() {
        // A header that reads, naming a system that does not. The name comes back whole, since it
        // is what a person holding the file has to go and look for.
        struct Case {
            name: &'static str,
            system: &'static str,
        }
        let cases = [
            Case {
                name: "a system the crate runs, but not under faults",
                system: "pingpong",
            },
            Case {
                name: "a system named in another case than the one it is written in",
                system: "Quorum",
            },
            Case {
                name: "a system of somebody else's, holding the word the seed follows",
                system: "my seed store",
            },
        ];
        for case in cases {
            let text = format!(
                "chronoloop repro {} seed 7\nfailed at step 0: gone\nchronoloop faults\n",
                case.system
            );
            assert_eq!(
                text.parse::<Repro>(),
                Err(ParseReproError::UnknownSystem {
                    name: case.system.to_owned()
                }),
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn a_repro_that_could_not_be_read_says_where_to_look() {
        assert_eq!(
            ReproError::HeldUp.to_string(),
            "a repro names the failure to expect, and this run held up"
        );
        assert_eq!(
            ParseReproError::MissingHeader.to_string(),
            "a repro is empty and names no seed"
        );
        assert_eq!(
            ParseReproError::BadHeader.to_string(),
            "expected a first line reading \"chronoloop repro <system> seed <seed>\""
        );
        assert_eq!(
            ParseReproError::UnknownSystem {
                name: "web".to_owned()
            }
            .to_string(),
            "line 1: no system known here is called \"web\""
        );
        let two_lines = ReproError::BadSystemName {
            name: "two\nlines".to_owned(),
        };
        assert_eq!(
            two_lines.to_string(),
            "a repro names its system on one line, which \"two\\nlines\" cannot be"
        );
        assert_eq!(
            ParseReproError::Refused { source: two_lines }.to_string(),
            "line 1: a repro names its system on one line, which \"two\\nlines\" cannot be"
        );
        assert_eq!(
            ParseReproError::BadFailure {
                source: ParseOutcomeError::Malformed
            }
            .to_string(),
            "line 2: expected \"passed\", or a failure written as \"failed at step <n>: <reason>\""
        );
        assert_eq!(
            ParseReproError::Refused {
                source: ReproError::HeldUp
            }
            .to_string(),
            "line 2: a repro names the failure to expect, and this run held up"
        );
        assert_eq!(
            ParseReproError::BadSchedule.to_string(),
            "expected a third line reading \"chronoloop faults\""
        );
        assert_eq!(
            ParseReproError::BadFault {
                line: 5,
                source: ParseFaultError::Malformed
            }
            .to_string()
            .split_once(':')
            .map(|(where_, _)| where_.to_string()),
            Some("line 5".to_string())
        );
    }
}
