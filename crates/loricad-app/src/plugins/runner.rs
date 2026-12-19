//! Starting, watching and stopping plugin processes. Each runs as a program
//! of its own, on a socket made for it, so a crash or a hang costs only that
//! plugin: the page shows it as Failed with the last lines it printed.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};

use super::hub::Hub;
use super::launch::{program_for, scopes_of, Env};
use super::port::Port;
use super::{Manifest, Plugin};
use crate::automation::{AutomationCore, SocketServer};

/// Lines of output kept per plugin, and the longest line kept.
const LOG_LINES: usize = 40;
const LINE_MAX: usize = 400;
/// How many of the last lines the page shows when a plugin fails.
const TAIL_SHOWN: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not started: switched off, or not yet looked at.
    Stopped,
    /// Its Python packages are being installed before it starts.
    Preparing,
    Running,
    /// It could not be started or it ended badly; the reason is a sentence.
    Failed(String),
    /// It ran and ended by itself, with success.
    Finished,
}

/// Why a plugin could not be started, as a sentence for the page.
struct Failure(String);

type Log = Arc<Mutex<VecDeque<String>>>;

struct Live {
    id: String,
    hub: Arc<Hub>,
    port: Arc<Port>,
    child: Child,
    /// The socket the plugin talks to; it lives as long as the process.
    _socket: SocketServer,
    log: Log,
}

impl Drop for Live {
    fn drop(&mut self) {
        // Its commands go, and any that is running ends.
        self.hub.remove_port(&self.id);
        self.port.close();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What the thread that makes a plugin's Python environment sends back: the
/// Python to run it with, or why that could not be made.
type Prepared = mpsc::Receiver<Result<PathBuf, super::venv::Failed>>;

#[derive(Default)]
pub struct Runner {
    hub: Arc<Hub>,
    live: HashMap<String, Live>,
    /// Plugins that ended, and how. A plugin here is not started again until
    /// it is switched off and on.
    ended: HashMap<String, Status>,
    /// Plugins waiting for their Python packages.
    preparing: HashMap<String, Prepared>,
    /// Held while an environment is made: one at a time, so two pips never
    /// write to one folder.
    one_at_a_time: Arc<Mutex<()>>,
}

impl Runner {
    /// A runner whose plugins register their commands in `hub`.
    pub fn new(hub: Arc<Hub>) -> Runner {
        Runner {
            hub,
            live: HashMap::new(),
            ended: HashMap::new(),
            preparing: HashMap::new(),
            one_at_a_time: Arc::default(),
        }
    }

    pub fn status(&self, id: &str) -> Status {
        if self.live.contains_key(id) {
            Status::Running
        } else if self.preparing.contains_key(id) {
            Status::Preparing
        } else {
            self.ended.get(id).cloned().unwrap_or(Status::Stopped)
        }
    }

    /// Make what runs match what is switched on: start each enabled, usable
    /// plugin that is not running and has not just ended, and stop the rest.
    pub fn sync(
        &mut self,
        plugins: &[Plugin],
        enabled: &[String],
        core: &AutomationCore,
        env: &Env,
    ) {
        let wanted: Vec<&Plugin> = plugins
            .iter()
            .filter(|p| p.problem().is_none() && enabled.contains(&p.id))
            .collect();
        let stale: Vec<String> = self
            .live
            .keys()
            .chain(self.ended.keys())
            .chain(self.preparing.keys())
            .filter(|id| !wanted.iter().any(|p| &p.id == *id))
            .cloned()
            .collect();
        for id in stale {
            self.stop(&id);
        }
        for plugin in wanted {
            if self.live.contains_key(&plugin.id) || self.ended.contains_key(&plugin.id) {
                continue;
            }
            match self.preparing.get(&plugin.id).map(|rx| rx.try_recv()) {
                None => self.begin(plugin, core, env),
                Some(Err(mpsc::TryRecvError::Empty)) => {}
                Some(Ok(Ok(python))) => {
                    self.preparing.remove(&plugin.id);
                    let env = Env {
                        python,
                        ..env.clone()
                    };
                    self.start(plugin, core, &env);
                }
                Some(failed) => {
                    self.preparing.remove(&plugin.id);
                    let why = match failed {
                        Ok(Err(why)) => why.0,
                        _ => "Its packages could not be prepared.".to_string(),
                    };
                    self.ended.insert(plugin.id.clone(), Status::Failed(why));
                }
            }
        }
    }

    /// Notice plugins that have ended.
    pub fn poll(&mut self) {
        let mut done = Vec::new();
        for (id, live) in &mut self.live {
            match live.child.try_wait() {
                Ok(None) => {}
                Ok(Some(code)) => done.push((id.clone(), Some(code.code()))),
                Err(_) => done.push((id.clone(), None)),
            }
        }
        for (id, code) in done {
            let tail = self
                .live
                .get(&id)
                .map(|l| tail_of(&l.log))
                .unwrap_or_default();
            self.live.remove(&id);
            let status = match code {
                Some(Some(0)) => Status::Finished,
                Some(Some(n)) => Status::Failed(format!("Stopped with code {n}.{tail}")),
                _ => Status::Failed(format!("Stopped unexpectedly.{tail}")),
            };
            self.ended.insert(id, status);
        }
    }

    /// Stop one plugin and forget how it ended.
    pub fn stop(&mut self, id: &str) {
        self.live.remove(id);
        self.ended.remove(id);
        // The thread making its packages finishes on its own; nothing waits for it.
        self.preparing.remove(id);
    }

    /// Start a plugin now, or after its Python packages are in place.
    fn begin(&mut self, plugin: &Plugin, core: &AutomationCore, env: &Env) {
        let Ok(manifest) = &plugin.manifest else {
            return;
        };
        if manifest.dependencies.is_empty() {
            self.start(plugin, core, env);
            return;
        }
        let Some(root) = env.venv_root.clone() else {
            let why = "There is no folder to keep its packages in.".to_string();
            self.ended.insert(plugin.id.clone(), Status::Failed(why));
            return;
        };
        let (id, dir, deps, base) = (
            plugin.id.clone(),
            plugin.dir.clone(),
            manifest.dependencies.clone(),
            env.python.clone(),
        );
        let (tx, rx) = mpsc::channel();
        let lock = Arc::clone(&self.one_at_a_time);
        let spawned = std::thread::Builder::new()
            .name("plugin-packages".into())
            .spawn(move || {
                let _one_at_a_time = lock.lock();
                let _ = tx.send(super::venv::prepare(&root, &id, &base, &dir, &deps));
            });
        match spawned {
            Ok(_) => {
                self.preparing.insert(plugin.id.clone(), rx);
            }
            Err(e) => {
                let why = format!("Its packages could not be prepared: {e}");
                self.ended.insert(plugin.id.clone(), Status::Failed(why));
            }
        }
    }

    fn start(&mut self, plugin: &Plugin, core: &AutomationCore, env: &Env) {
        let Ok(manifest) = &plugin.manifest else {
            return;
        };
        match launch(plugin, manifest, core, env, &self.hub) {
            Ok(live) => {
                self.live.insert(plugin.id.clone(), live);
            }
            Err(reason) => {
                self.ended
                    .insert(plugin.id.clone(), Status::Failed(reason.0));
            }
        }
    }
}

fn tail_of(log: &Log) -> String {
    let Ok(log) = log.lock() else {
        return String::new();
    };
    let lines: Vec<&str> = log
        .iter()
        .map(String::as_str)
        .filter(|l| !l.trim().is_empty())
        .collect();
    let from = lines.len().saturating_sub(TAIL_SHOWN);
    match &lines[from..] {
        [] => String::new(),
        last => format!(" Last output: {}", last.join(" | ")),
    }
}

fn launch(
    plugin: &Plugin,
    manifest: &Manifest,
    core: &AutomationCore,
    env: &Env,
    hub: &Arc<Hub>,
) -> Result<Live, Failure> {
    let run_dir = env
        .run_dir
        .as_deref()
        .ok_or_else(|| Failure("There is no runtime folder for the plugin's socket.".into()))?;
    loricad_api::instance::create_private_dir(run_dir)
        .map_err(|e| Failure(format!("The runtime folder cannot be made: {e}")))?;
    let scopes = scopes_of(&manifest.permissions);
    let port = Arc::new(
        Port::new(
            &plugin.id,
            &manifest.name,
            scopes.contains(&loricad_api::Scope::DrawingWrite),
        )
        .reading(scopes.contains(&loricad_api::Scope::DrawingRead)),
    );
    let socket =
        SocketServer::start_plugin(run_dir, core, scopes, Arc::clone(&port), Arc::clone(hub))
            .map_err(|e| Failure(format!("The plugin's socket cannot be made: {e}")))?;
    let program = program_for(&plugin.dir, &manifest.entry, &env.python);
    if !plugin.dir.join(&manifest.entry).is_file() {
        return Err(Failure(format!(
            "The entry \"{}\" is not in the plugin's folder.",
            manifest.entry
        )));
    }
    let mut command = Command::new(&program.program);
    command
        .args(&program.args)
        .current_dir(&plugin.dir)
        .env("LORICAD_ENDPOINT", socket.endpoint())
        .env("LORICAD_TOKEN", socket.token())
        .env("LORICAD_PLUGIN_ID", &plugin.id)
        .env("LORICAD_API_VERSION", super::API_VERSION.to_string())
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.env("LORICAD_PLUGIN_DIR", &plugin.dir);
    if let Some(data) = env.data_root.as_ref().map(|root| root.join(&plugin.id)) {
        // Best effort: a plugin that needs the folder says so itself.
        if std::fs::create_dir_all(&data).is_ok() {
            command.env("LORICAD_DATA_DIR", data);
        }
    }
    if let Some(sdk) = &env.sdk {
        command.env("PYTHONPATH", sdk);
    }
    crate::no_console::no_window(&mut command);
    let mut child = command.spawn().map_err(|e| {
        Failure(if e.kind() == std::io::ErrorKind::NotFound {
            format!(
                "\"{}\" was not found. Install Python, or set LORICAD_PYTHON to its path.",
                program.program.display()
            )
        } else {
            format!("It could not be started: {e}")
        })
    })?;
    let log: Log = Arc::default();
    if let Some(out) = child.stdout.take() {
        watch(out, &log);
    }
    if let Some(err) = child.stderr.take() {
        watch(err, &log);
    }
    Ok(Live {
        id: plugin.id.clone(),
        hub: Arc::clone(hub),
        port,
        child,
        _socket: socket,
        log,
    })
}

/// Keep what `stream` prints, a line at a time, until it closes.
fn watch<R: Read + Send + 'static>(stream: R, log: &Log) {
    let log = Arc::clone(log);
    let _ = std::thread::Builder::new()
        .name("plugin-output".into())
        .spawn(move || {
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let line: String = line.chars().take(LINE_MAX).collect();
                if let Ok(mut log) = log.lock() {
                    if log.len() == LOG_LINES {
                        log.pop_front();
                    }
                    log.push_back(line);
                }
            }
        });
}
