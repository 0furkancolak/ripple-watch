//! Stopping all processes and slowing loops down has to work in every way of running a command.

mod support;

use support::{Fixture, Watch, is_running};

/// Starts `script` in one of the ways. `$LOG` stands for the log.
type Start = fn(&Fixture, &str) -> Watch;

fn with_options(fixture: &Fixture, script: &str, options: &[&str]) -> Watch {
    let options = [&["--debounce", "20"], options].concat();
    fixture.watch(&options, &["sh", "-c", &fixture.script(script)])
}

fn with_config(fixture: &Fixture, script: &str, order: &str) -> Watch {
    let rule = |name: &str, script: &str| {
        format!("[[rule]]\nname = \"{name}\"\ndebounce = 20\ncommand = '''{script}'''\n")
    };
    fixture.write_config(&format!("order = \"{order}\"\n{}{}", rule("one", "true"), rule("two", script)));
    fixture.watch(&["run"], &[])
}

/// Not the default one.
const OTHER_SIGNAL: &str = if cfg!(windows) { "KILL" } else { "HUP" };

const WAYS: [(&str, Start); 8] = [
    ("quiet", |fixture, script| with_options(fixture, script, &["--quiet"])),
    ("events", |fixture, script| with_options(fixture, script, &["--events", "create,change"])),
    ("poll", |fixture, script| with_options(fixture, script, &["--poll", "50"])),
    ("timeout", |fixture, script| with_options(fixture, script, &["--timeout", "60000"])),
    ("signal", |fixture, script| with_options(fixture, script, &["--signal", OTHER_SIGNAL])),
    ("placeholder", |fixture, script| {
        let command = ["sh", "-c", &fixture.script(script), "sh", "{path}"];
        let watch = fixture.watch(&["--debounce", "20"], &command);
        watch.wait_for_output("waiting for a change");
        fixture.write("first", "");
        watch
    }),
    ("parallel", |fixture, script| with_config(fixture, script, "parallel")),
    ("sequential", |fixture, script| with_config(fixture, script, "sequential")),
];

#[test]
fn children_of_the_command_never_survive_it() {
    std::thread::scope(|scope| {
        for (way, start) in WAYS {
            scope.spawn(move || {
                let fixture = Fixture::new();
                let mut watch = start(&fixture, "sleep 60 & echo $! >> $LOG; wait");
                fixture.wait_for_runs(1);
                fixture.write("a", "");
                let children = fixture.wait_for_runs(2);
                assert!(!is_running(&children[0]), "{way}");
                watch.interrupt(support::SIGTERM);
                assert!(fixture.runs().iter().all(|child| !is_running(child)), "{way}");
            });
        }
    });
}

/// Ten, and one start that takes unusually long hides the rhythm of a loop for up to six more runs. The shell
/// of Git has such starts now and then, and so has a busy machine.
const MAX_RUNS_UNTIL_SLOWDOWN: usize = 16;

fn assert_loop_is_slowed_down(way: &str, start: Start) {
    let fixture = Fixture::new();
    fixture.write("state", "");
    let watch = start(&fixture, "echo run >> $LOG; date +%N > state");
    watch.wait_for_output("on every run");
    assert!(fixture.runs().len() <= MAX_RUNS_UNTIL_SLOWDOWN, "{way}: {} runs", fixture.runs().len());
}

#[cfg(unix)]
#[test]
fn loops_are_slowed_down() {
    std::thread::scope(|scope| {
        for (way, start) in WAYS {
            scope.spawn(move || assert_loop_is_slowed_down(way, start));
        }
    });
}

/// A loop shows in its steady rhythm. The shell of Git starts processes so slowly that eight loops
/// side by side disturb each other's rhythm.
#[cfg(windows)]
#[test]
fn loops_are_slowed_down() {
    for (way, start) in WAYS {
        assert_loop_is_slowed_down(way, start);
    }
}
