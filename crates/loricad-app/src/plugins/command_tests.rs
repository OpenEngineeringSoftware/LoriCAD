//! Plugin commands from the command line to the drawing, with a real Python
//! program: it registers a command, the test thread types the name and
//! answers the prompts as the user would, and the drawing is looked at after.
//! Skipped when this machine has no Python.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use loricad_core::{Entity, Point};

use super::launch::{python, Env};
use super::{Manifest, Plugin, Runner, Source};
use crate::automation::{fresh_instance_id, AutomationCore};
use crate::state::AppState;

struct Rig {
    root: PathBuf,
    env: Env,
    core: AutomationCore,
    state: AppState,
    runner: Runner,
}

impl Drop for Rig {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.runner));
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A rig with one plugin running `script`, or `None` with no Python here.
fn rig(name: &str, permissions: &str, script: &str) -> Option<Rig> {
    let root = std::env::temp_dir().join(format!("lc_cmd_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("plug");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.py"), script).unwrap();
    let env = Env {
        python: python(None, std::env::var_os("LORICAD_PYTHON").as_deref()),
        sdk: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sdk/python")),
        run_dir: Some(root.join("run")),
        data_root: Some(root.join("data")),
        venv_root: Some(root.join("venvs")),
    };
    let found = std::process::Command::new(&env.python)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !found {
        let _ = std::fs::remove_dir_all(&root);
        return None;
    }
    let text = format!(
        "id = \"plug\"\nname = \"Plug\"\nversion = \"1\"\napi = 1\nentry = \"main.py\"\n{permissions}"
    );
    let plugin = Plugin {
        id: "plug".into(),
        dir,
        source: Source::User,
        manifest: Manifest::parse(&text),
    };
    let state = AppState::new();
    let core = AutomationCore::new(fresh_instance_id(), Box::new(|| {}));
    let mut runner = Runner::new(Arc::clone(&state.automation.plugin_hub));
    runner.sync(&[plugin], &["plug".to_string()], &core, &env);
    Some(Rig {
        root,
        env,
        core,
        state,
        runner,
    })
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl Rig {
    /// Wait for the plugin to register `name`, then type it.
    fn type_command(&mut self, name: &str) {
        let hub = Arc::clone(&self.state.automation.plugin_hub);
        until("the command to be registered", || {
            self.runner.poll();
            hub.find(name).is_some()
        });
        assert!(self.state.cmd_submit(name).is_none());
    }

    /// Answer each point prompt with the next of `answers`, until the command
    /// ends. Returns the prompts it was asked.
    fn answer_points(&mut self, answers: &[Point]) -> Vec<String> {
        let mut asked = Vec::new();
        let mut next = 0;
        let limit = Instant::now() + Duration::from_secs(30);
        while self.state.command_running() {
            assert!(Instant::now() < limit, "the command did not end");
            self.state.pump_command();
            if let Some(ask) = self.state.waiting() {
                asked.push(ask.message.clone());
                let at = answers[next.min(answers.len() - 1)];
                next += 1;
                self.state.answer_point(at);
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        asked
    }

    fn entities(&self) -> Vec<Entity> {
        let objects = self.state.session().document().objects();
        objects.iter().map(|o| o.entity.clone()).collect()
    }
}

const DRAW_IT: &str = r#"
import loricad

@loricad.command("DRAWIT", "Draw it")
def draw_it(cmd):
    a = cmd.get_point("First point")
    b = cmd.get_point("Second point", base=a)
    cmd.add_line(a, b)
    cmd.add_circle(b, 2)
    cmd.say("done")

loricad.run()
"#;

#[test]
fn a_plugin_command_asks_the_user_and_draws_in_one_undo_step() {
    let Some(mut rig) = rig("draw", "[permissions]\nwrite = true\n", DRAW_IT) else {
        return;
    };
    rig.type_command("drawit");
    let asked = rig.answer_points(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0)]);
    assert_eq!(asked, ["First point", "Second point"]);
    let drawn = rig.entities();
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(matches!(&drawn[0], Entity::Line { end, .. } if (end.x - 10.0).abs() < 1e-9));
    assert!(matches!(&drawn[1], Entity::Circle { radius, .. } if (*radius - 2.0).abs() < 1e-9));
    rig.state.undo();
    assert!(rig.entities().is_empty(), "both went in one undo step");
}

#[test]
fn cancelling_a_prompt_draws_nothing_and_the_plugin_serves_the_next_run() {
    let Some(mut rig) = rig("cancel", "[permissions]\nwrite = true\n", DRAW_IT) else {
        return;
    };
    rig.type_command("DRAWIT");
    until("the first prompt", || {
        rig.state.pump_command();
        rig.state.waiting().is_some()
    });
    rig.state.answer_point(Point::new(1.0, 1.0));
    until("the second prompt", || {
        rig.state.pump_command();
        rig.state
            .waiting()
            .is_some_and(|a| a.message == "Second point")
    });
    rig.state.cancel_command();
    assert!(!rig.state.command_running());
    assert!(rig.entities().is_empty());
    // The plugin's function was told, gave up and is ready again.
    rig.type_command("DRAWIT");
    rig.answer_points(&[Point::new(0.0, 0.0), Point::new(5.0, 0.0)]);
    assert_eq!(rig.entities().len(), 2);
    assert_eq!(rig.runner.status("plug"), super::Status::Running);
}

#[test]
fn a_plugin_that_did_not_ask_to_write_cannot_add() {
    let script = r#"
import loricad

@loricad.command("NOPE", "No")
def nope(cmd):
    cmd.add_line((0, 0), (1, 1))

loricad.run()
"#;
    let Some(mut rig) = rig("readonly", "", script) else {
        return;
    };
    rig.type_command("NOPE");
    rig.answer_points(&[Point::new(0.0, 0.0)]);
    assert!(rig.entities().is_empty());
    let said: Vec<String> = rig.state.cmdline.shown_log().collect();
    assert!(said.iter().any(|l| l.contains("did not ask")), "{said:?}");
}

#[test]
fn a_command_whose_function_fails_says_why_and_keeps_nothing() {
    let script = r#"
import loricad

@loricad.command("BOOM", "Boom")
def boom(cmd):
    cmd.add_line((0, 0), (1, 1))
    raise RuntimeError("it broke")

loricad.run()
"#;
    let Some(mut rig) = rig("boom", "[permissions]\nwrite = true\n", script) else {
        return;
    };
    rig.type_command("BOOM");
    rig.answer_points(&[Point::new(0.0, 0.0)]);
    assert!(rig.entities().is_empty());
    let said: Vec<String> = rig.state.cmdline.shown_log().collect();
    assert!(said.iter().any(|l| l.contains("it broke")), "{said:?}");
}

#[test]
fn a_plugin_that_stops_takes_its_commands_with_it() {
    let Some(mut rig) = rig("gone", "", DRAW_IT) else {
        return;
    };
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the command to be registered", || {
        rig.runner.poll();
        hub.find("DRAWIT").is_some()
    });
    let core = &rig.core;
    rig.runner.sync(&[], &[], core, &rig.env);
    assert!(hub.find("DRAWIT").is_none());
}

/// The plugin that ships with the program: its folder is a valid package, and
/// both commands draw what their prompts describe, each in one undo step.
#[test]
fn the_bundled_example_is_a_valid_plugin_and_its_commands_draw() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let found = super::discover(Some(&folder), None);
    let example = found.iter().find(|p| p.id == "example").unwrap();
    assert_eq!(example.problem(), None);
    let manifest = example.manifest.as_ref().unwrap();
    assert!(manifest.permissions.write && !manifest.permissions.read);
    assert!(example.dir.join(&manifest.icon).is_file());
    let script = std::fs::read_to_string(example.dir.join(&manifest.entry)).unwrap();
    let Some(mut rig) = rig(
        "example",
        "[permissions]
write = true
",
        &script,
    ) else {
        return;
    };
    // Numbers are typed; points and the distance (a second point) are clicked.
    let run = |rig: &mut Rig, name: &str, count: &str| {
        rig.type_command(name);
        let limit = Instant::now() + Duration::from_secs(30);
        let mut clicks = [Point::new(0.0, 0.0), Point::new(10.0, 0.0)].into_iter();
        while rig.state.command_running() {
            assert!(Instant::now() < limit, "the command did not end");
            rig.state.pump_command();
            match rig.state.waiting().map(|a| a.message.clone()) {
                Some(m) if m.starts_with("Number") => assert!(rig.state.answer_typed(count)),
                Some(_) => rig.state.answer_point(clicks.next().unwrap()),
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    };
    run(&mut rig, "RAYS", "6");
    let drawn = rig.entities();
    assert_eq!(drawn.len(), 6, "{drawn:?}");
    assert!(drawn
        .iter()
        .all(|e| matches!(e, Entity::Line { start, .. } if start.x.abs() < 1e-9)));
    run(&mut rig, "STAR", "5");
    let drawn = rig.entities();
    assert_eq!(drawn.len(), 7);
    assert!(
        matches!(&drawn[6], Entity::Polyline { points, closed: true, .. } if points.len() == 10)
    );
    rig.state.undo();
    assert_eq!(rig.entities().len(), 6, "the star was one undo step");
}

// Events, panels and extension data.
mod more;
// Forms.
mod forms;
// The bundled gears plugin.
mod gears;
