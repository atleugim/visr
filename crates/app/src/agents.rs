//! Which coding agent runs in a terminal, and which model it uses. The core doesn't say the model,
//! so it is read from where each agent keeps its own sessions, else from the agent's command line.

use std::fs::{File, ReadDir, symlink_metadata};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hc_proto::types::{Terminal, TerminalState};
use serde_json::Value;
use ui::logos::Logo;

/// How much of the end of a session is read. Long tool results sit between two mentions of the
/// model, so it is more than a few lines.
const TAIL: u64 = 2 * 1024 * 1024;
/// PID records and session headers are small and must fit in this limit to be parsed.
const SESSION_METADATA_LIMIT: u64 = 16 * 1024;

/// A coding agent Visr knows by its logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Agent {
  Claude,
  Codex,
  Copilot,
  Cursor,
  Gemini,
  OpenCode,
  Pi,
}

/// The commands and names each agent goes by.
const NAMES: &[(&str, Agent)] = &[
  ("claude", Agent::Claude),
  ("claude-code", Agent::Claude),
  ("codex", Agent::Codex),
  ("copilot", Agent::Copilot),
  ("cursor-agent", Agent::Cursor),
  ("gemini", Agent::Gemini),
  ("gemini-cli", Agent::Gemini),
  ("opencode", Agent::OpenCode),
  ("pi", Agent::Pi),
  ("pi-coding-agent", Agent::Pi),
];

/// What runs an agent that is a script.
const INTERPRETERS: &[&str] = &["node", "bun", "deno"];

/// A command's name, without its folder or the extension of a program or a script.
fn command_name(command: &str) -> &str {
  let file = command.rsplit(['/', '\\']).next().unwrap_or(command);
  [".exe", ".cmd", ".js", ".mjs", ".cjs"]
    .iter()
    .find_map(|extension| file.strip_suffix(extension))
    .unwrap_or(file)
}

impl Agent {
  /// The agent in `terminal`, from what its program says it is, else from what runs in it.
  pub(crate) fn of(terminal: &Terminal) -> Option<Self> {
    let app = terminal.status.as_ref().map(|status| status.app.as_str());
    let foreground = terminal.foreground.as_ref();
    let program = foreground.map(|foreground| foreground.name.as_str());
    let command = foreground.map_or(terminal.argv.as_slice(), |foreground| &foreground.argv);
    app
      .into_iter()
      .chain(program)
      .find_map(Self::named)
      .or_else(|| Self::from_command(command))
  }

  /// A script may be named after its interpreter, but other arguments do not identify an agent.
  fn from_command(command: &[String]) -> Option<Self> {
    let program = command.first()?;
    Self::named(program).or_else(|| {
      INTERPRETERS
        .contains(&command_name(program))
        .then(|| Self::named(command.get(1)?))?
    })
  }

  fn named(command: &str) -> Option<Self> {
    let name = command_name(command);
    NAMES
      .iter()
      .find(|(known, _)| name.eq_ignore_ascii_case(known))
      .map(|(_, agent)| *agent)
  }

  /// What the agent is called in a sentence.
  pub(crate) fn name(self) -> &'static str {
    match self {
      Self::Claude => "Claude",
      Self::Codex => "Codex",
      Self::Copilot => "Copilot",
      Self::Cursor => "Cursor",
      Self::Gemini => "Gemini",
      Self::OpenCode => "OpenCode",
      Self::Pi => "Pi",
    }
  }

  pub(crate) fn logo(self) -> Logo {
    match self {
      Self::Claude => Logo::Claude,
      Self::Codex => Logo::OpenAi,
      Self::Copilot => Logo::Copilot,
      Self::Cursor => Logo::Cursor,
      Self::Gemini => Logo::Gemini,
      Self::OpenCode => Logo::OpenCode,
      Self::Pi => Logo::Pi,
    }
  }
}

/// The logo of whoever makes `model`, by the family in its name. `None` for one Visr doesn't know.
pub(crate) fn model_logo(model: &str) -> Option<Logo> {
  const FAMILIES: &[(&str, Logo)] = &[
    ("claude", Logo::Claude),
    ("opus", Logo::Claude),
    ("sonnet", Logo::Claude),
    ("haiku", Logo::Claude),
    ("fable", Logo::Claude),
    ("gpt", Logo::OpenAi),
    ("codex", Logo::OpenAi),
    ("gemini", Logo::Gemini),
    ("gemma", Logo::Gemini),
    ("grok", Logo::Grok),
    ("deepseek", Logo::DeepSeek),
    ("mistral", Logo::Mistral),
    ("devstral", Logo::Mistral),
    ("codestral", Logo::Mistral),
    ("qwen", Logo::Qwen),
    ("kimi", Logo::Kimi),
    ("glm", Logo::Zai),
    ("llama", Logo::Meta),
    ("minimax", Logo::MiniMax),
  ];
  let name = model.to_ascii_lowercase();
  let known = FAMILIES
    .iter()
    .find(|(family, _)| name.contains(family))
    .map(|(_, logo)| *logo);
  // OpenAI's reasoning models are an `o` and a number.
  let is_o_series = || {
    let mut letters = name.chars();
    letters.next() == Some('o') && letters.next().is_some_and(|next| next.is_ascii_digit())
  };
  known.or_else(|| is_o_series().then_some(Logo::OpenAi))
}

/// What is needed to find an agent's model, taken from its terminal so it can be read off the UI
/// thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Probe {
  agent: Agent,
  pid: Option<u32>,
  cwd: PathBuf,
  command: Vec<String>,
  pi_custom_storage: bool,
  /// Only agents without process-to-session records need this check.
  shares_folder: bool,
}

/// The observed label and, when available, the transcript verified by a process record.
#[derive(Clone, Debug, Default)]
pub(crate) struct Model {
  name: Option<String>,
  session: Option<PathBuf>,
}

impl Model {
  pub(crate) fn name(&self) -> Option<&str> {
    self.name.as_deref()
  }
}

impl Probe {
  /// The probe for the agent in `terminal`, if there is one, among all the terminals of the core.
  pub(crate) fn of(terminal: &Terminal, all: &[Terminal]) -> Option<Self> {
    if terminal.state != TerminalState::Live {
      return None;
    }
    let agent = Agent::of(terminal)?;
    let cwd = cwd_of(terminal);
    let shares_folder = matches!(agent, Agent::Codex | Agent::Pi)
      && all.iter().any(|other| {
        other.address != terminal.address
          && other.state == TerminalState::Live
          && cwd_of(other) == cwd
          && Agent::of(other) == Some(agent)
      });
    let foreground = terminal.foreground.as_ref();
    let command = match foreground {
      Some(foreground)
        if !foreground.argv.is_empty() || Agent::from_command(&terminal.argv) != Some(agent) =>
      {
        &foreground.argv
      }
      _ => &terminal.argv,
    };
    let pi_custom_storage = agent == Agent::Pi
      && command.iter().chain(&terminal.argv).any(|argument| {
        let name = argument
          .split_once('=')
          .map_or(argument.as_str(), |(name, _)| name);
        matches!(name, "--session" | "--session-dir" | "--no-session")
      });
    Some(Self {
      agent,
      pid: foreground.map(|foreground| foreground.pid),
      cwd: PathBuf::from(cwd),
      command: command.clone(),
      pi_custom_storage,
      shares_folder,
    })
  }

  /// A peer's transcript stays on disk after that peer exits. Keep folder attribution
  /// ambiguous while the same process is still in the same folder.
  pub(crate) fn keep_folder_ambiguity(&mut self, previous: &Self) {
    self.shares_folder |= previous.shares_folder
      && self.agent == previous.agent
      && self.pid == previous.pid
      && self.cwd == previous.cwd;
  }

  /// The model without its provider. Session files must be read off the UI thread.
  pub(crate) fn model(&self, previous: &Model) -> Model {
    let session = if self.agent == Agent::Claude {
      agent_dir("CLAUDE_CONFIG_DIR", ".claude").and_then(|dir| self.claude_session(&dir))
    } else {
      None
    };
    let from_session = match self.agent {
      Agent::Claude => session
        .as_deref()
        .and_then(open_session_file)
        .and_then(|file| last_in(file, claude_line)),
      Agent::Codex => agent_dir("CODEX_HOME", ".codex").and_then(|dir| self.codex_model(&dir)),
      Agent::Pi => {
        agent_dir("PI_CODING_AGENT_DIR", ".pi/agent").and_then(|dir| self.pi_model(&dir))
      }
      Agent::OpenCode | Agent::Copilot | Agent::Cursor | Agent::Gemini => None,
    };
    let name = model_name(from_session.as_deref())
      .or_else(|| retained_model(session.as_deref(), previous))
      .or_else(|| model_name(self.flag(&["--model", "-m"])));
    Model { name, session }
  }

  /// The value of the first of `names` on a command line, as `--model x` or `--model=x`.
  fn flag(&self, names: &[&str]) -> Option<&str> {
    self
      .command
      .iter()
      .enumerate()
      .find_map(|(index, argument)| {
        if names.contains(&argument.as_str()) {
          return self
            .command
            .get(index + 1)
            .map(String::as_str)
            .filter(|value| !value.starts_with('-'));
        }
        let (name, value) = argument.split_once('=')?;
        names.contains(&name).then_some(value)
      })
  }

  /// Claude Code records which session belongs to each of its processes.
  fn claude_session(&self, config: &Path) -> Option<PathBuf> {
    let sessions = config.join("sessions");
    let projects = config.join("projects");
    if !is_session_dir(&sessions) || !is_session_dir(&projects) {
      return None;
    }
    let running = sessions.join(format!("{}.json", self.pid?));
    let mut record = Vec::new();
    open_session_file(&running)?
      .take(SESSION_METADATA_LIMIT + 1)
      .read_to_end(&mut record)
      .ok()?;
    if record.len() as u64 > SESSION_METADATA_LIMIT {
      return None;
    }
    let running: Value = serde_json::from_slice(&record).ok()?;
    let session = running["sessionId"].as_str()?;
    if session.is_empty()
      || !session
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
      return None;
    }
    let cwd = running["cwd"].as_str()?;
    // A surviving PID record can belong to another process after the PID was reused.
    if !self.cwd.as_os_str().is_empty() && Path::new(cwd) != self.cwd {
      return None;
    }
    let folder: String = cwd
      .chars()
      .map(|letter| match letter {
        'a'..='z' | 'A'..='Z' | '0'..='9' => letter,
        _ => '-',
      })
      .collect();
    if folder.is_empty() {
      return None;
    }
    let project = projects.join(folder);
    if !is_session_dir(&project) {
      return None;
    }
    Some(project.join(format!("{session}.jsonl")))
  }

  /// Codex writes the model at the start of each turn. Its sessions are filed by day, so the folder
  /// is in each one's first line.
  fn codex_model(&self, config: &Path) -> Option<String> {
    if self.shares_folder || self.cwd.as_os_str().is_empty() {
      return None;
    }
    let mut sessions = Vec::new();
    sessions_under(&config.join("sessions"), &mut sessions);
    sessions.sort_unstable_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    let (_, path) = sessions
      .into_iter()
      .take(50)
      .find(|(_, path)| codex_folder(path).is_some_and(|folder| folder == self.cwd))?;
    last_in(open_session_file(&path)?, codex_line)
  }

  /// Pi keeps a folder of sessions for each folder it runs in, and notes the model when it changes
  /// and in each answer.
  fn pi_model(&self, config: &Path) -> Option<String> {
    // A session argument may be an arbitrary file. Don't follow it or guess another session.
    if self.pi_custom_storage || self.shares_folder || self.cwd.as_os_str().is_empty() {
      return None;
    }
    let cwd = self.cwd.to_str()?;
    let folder = cwd
      .trim_start_matches(['/', '\\'])
      .replace(['/', '\\', ':'], "-");
    let sessions = config.join("sessions");
    if !is_session_dir(&sessions) {
      return None;
    }
    let folder = sessions.join(format!("--{folder}--"));
    let (_, path) = session_entries(&folder)?
      .filter_map(|entry| session_file(&entry.ok()?.path()))
      .max_by_key(|(modified, _)| *modified)?;
    let file = open_session_file(&path)?;
    let header = session_header(&file)?;
    // Pi escapes folder names, so two different working directories can map to the same folder.
    if header["type"] != "session" || Path::new(header["cwd"].as_str()?) != self.cwd {
      return None;
    }
    last_in(file, pi_line)
  }
}

/// A session root comes from Visr's own environment, never from the terminal's argv.
fn agent_dir(variable: &str, default: &str) -> Option<PathBuf> {
  let path = match std::env::var_os(variable) {
    Some(path) => PathBuf::from(path),
    None => std::env::home_dir()?.join(default),
  };
  path.is_absolute().then_some(path)
}

/// The folder a terminal is in: its program's, else the one it started in.
pub(crate) fn cwd_of(terminal: &Terminal) -> &str {
  terminal
    .foreground
    .as_ref()
    .map_or(&terminal.cwd, |foreground| &foreground.cwd)
}

/// A model's name without its provider before it or its effort after it:
/// `github-copilot/gpt-6-luna:low` is `gpt-6-luna`.
fn short_name(model: &str) -> &str {
  let name = model.rsplit('/').next().unwrap_or(model);
  name.split([':', '[']).next().unwrap_or(name)
}

fn model_name(model: Option<&str>) -> Option<String> {
  model
    .map(short_name)
    .filter(|name| !name.is_empty())
    .map(str::to_string)
}

/// Don't carry a label over from a folder guess or from a different verified transcript.
fn retained_model(session: Option<&Path>, previous: &Model) -> Option<String> {
  if session.is_some() && session == previous.session.as_deref() {
    return previous.name.clone();
  }
  None
}

fn claude_line(line: &Value) -> Option<&str> {
  if line["type"] != "assistant" || line["isSidechain"] == true {
    return None;
  }
  // Claude Code's own messages, such as an API error, name a model that isn't one.
  line["message"]["model"]
    .as_str()
    .filter(|model| *model != "<synthetic>")
}

fn codex_line(line: &Value) -> Option<&str> {
  (line["type"] == "turn_context")
    .then(|| line["payload"]["model"].as_str())
    .flatten()
}

fn pi_line(line: &Value) -> Option<&str> {
  match line["type"].as_str()? {
    "model_change" => line["modelId"].as_str(),
    "message" => line["message"]["model"].as_str(),
    _ => None,
  }
}

/// What `read` finds last in a session with one JSON value per line. Only the end is read.
fn last_in(mut file: File, read: impl Fn(&Value) -> Option<&str>) -> Option<String> {
  let length = file.metadata().ok()?.len();
  file
    .seek(SeekFrom::Start(length.saturating_sub(TAIL)))
    .ok()?;
  let mut end = Vec::new();
  file.take(length.min(TAIL)).read_to_end(&mut end).ok()?;
  // The first line may be cut, and then it doesn't parse.
  end.rsplit(|byte| *byte == b'\n').find_map(|line| {
    let line: Value = serde_json::from_slice(line).ok()?;
    read(&line).map(str::to_string)
  })
}

/// The first record of an agent transcript, small enough to read without parsing its history.
fn session_header(file: &File) -> Option<Value> {
  let mut first = String::new();
  BufReader::new(file.take(SESSION_METADATA_LIMIT + 1))
    .read_line(&mut first)
    .ok()?;
  if first.len() as u64 > SESSION_METADATA_LIMIT {
    return None;
  }
  serde_json::from_str(&first).ok()
}

/// The folder a Codex session was started in.
fn codex_folder(path: &Path) -> Option<PathBuf> {
  let header = session_header(&open_session_file(path)?)?;
  if header["type"] != "session_meta" {
    return None;
  }
  header["payload"]["cwd"].as_str().map(PathBuf::from)
}

/// Every session file under `folder`, with when it was last written.
fn sessions_under(folder: &Path, found: &mut Vec<(SystemTime, PathBuf)>) {
  let Some(entries) = session_entries(folder) else {
    return;
  };
  for entry in entries.flatten() {
    let path = entry.path();
    // Not through links, which could lead back here.
    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
      sessions_under(&path, found);
    } else {
      found.extend(session_file(&path));
    }
  }
}

fn session_file(path: &Path) -> Option<(SystemTime, PathBuf)> {
  if path.extension()? != "jsonl" {
    return None;
  }
  let metadata = symlink_metadata(path).ok()?;
  if !metadata.is_file() {
    return None;
  }
  Some((metadata.modified().ok()?, path.to_path_buf()))
}

fn session_entries(folder: &Path) -> Option<ReadDir> {
  if !is_session_dir(folder) {
    return None;
  }
  std::fs::read_dir(folder).ok()
}

fn is_session_dir(path: &Path) -> bool {
  symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// Call only for paths inside Visr's configured agent directories.
fn open_session_file(path: &Path) -> Option<File> {
  if !symlink_metadata(path).ok()?.is_file() {
    return None;
  }
  let file = File::open(path).ok()?;
  file.metadata().ok()?.is_file().then_some(file)
}

#[cfg(test)]
mod tests {
  use hc_proto::types::{Foreground, Status, StatusState, TerminalState};
  use serde_json::json;

  use super::*;

  fn terminal(address: &str, argv: &[&str], foreground: Option<(&str, &[&str])>) -> Terminal {
    let owned = |argv: &[&str]| argv.iter().map(|part| part.to_string()).collect::<Vec<_>>();
    Terminal {
      address: address.into(),
      name: None,
      argv: owned(argv),
      cwd: "/work".into(),
      state: TerminalState::Live,
      labels: Default::default(),
      cols: 80,
      rows: 24,
      title: String::new(),
      status: None,
      foreground: foreground.map(|(name, argv)| Foreground {
        pid: 7,
        name: name.into(),
        argv: owned(argv),
        cwd: "/work".into(),
      }),
      template: None,
      exit_code: None,
      reason: None,
      parent: None,
    }
  }

  /// A folder of its own for a test, removed when it ends.
  struct Scratch(PathBuf);

  impl Scratch {
    fn new(name: &str) -> Self {
      let path = std::env::temp_dir().join(format!("visr-agents-{name}-{}", std::process::id()));
      std::fs::create_dir_all(&path).expect("make the temp folder");
      Self(path)
    }

    fn write(&self, path: &str, lines: &[Value]) {
      let path = self.0.join(path);
      std::fs::create_dir_all(path.parent().expect("it is in the folder")).expect("folder");
      let text: Vec<String> = lines.iter().map(Value::to_string).collect();
      std::fs::write(path, text.join("\n")).expect("write");
    }
  }

  impl Drop for Scratch {
    fn drop(&mut self) {
      let _ = std::fs::remove_dir_all(&self.0);
    }
  }

  fn probe(terminal: &Terminal) -> Probe {
    Probe::of(terminal, std::slice::from_ref(terminal)).expect("an agent runs in it")
  }

  #[test]
  fn an_agent_is_known_by_its_command_its_script_or_its_status() {
    let shell = |foreground| terminal("t1", &["/bin/zsh", "-l"], Some(foreground));
    let of = |terminal: &Terminal| Agent::of(terminal);
    assert_eq!(of(&shell(("claude", &["claude"]))), Some(Agent::Claude));
    assert_eq!(
      of(&shell(("node", &["node", "/opt/bin/codex.js"]))),
      Some(Agent::Codex)
    );
    assert_eq!(
      of(&shell(("opencode", &["C:\\bin\\opencode.exe"]))),
      Some(Agent::OpenCode)
    );
    assert_eq!(of(&shell(("vim", &["vim", "claude", "pi.md"]))), None);
    let mut renamed = shell(("node", &["node", "cli.js"]));
    assert_eq!(of(&renamed), None);
    renamed.status = Some(Status {
      state: StatusState::Working,
      app: "pi".into(),
      title: String::new(),
      msg: String::new(),
      progress: None,
    });
    assert_eq!(of(&renamed), Some(Agent::Pi));
  }

  #[test]
  fn a_model_is_known_by_its_family() {
    for (model, logo) in [
      ("claude-opus-5-6", Logo::Claude),
      ("gpt-6.2-sol", Logo::OpenAi),
      ("o5-mini", Logo::OpenAi),
      ("Gemini-4-pro", Logo::Gemini),
      ("glm-5p3-fast", Logo::Zai),
    ] {
      assert_eq!(model_logo(model), Some(logo), "{model}");
    }
    assert_eq!(model_logo("olmo"), None);
  }

  #[test]
  fn the_command_line_names_the_model_without_provider_or_effort() {
    let named = |argv: &[&str]| {
      let terminal = terminal("t1", argv, None);
      let probe = probe(&terminal);
      probe
        .flag(&["--model", "-m"])
        .map(|model| short_name(model).to_string())
    };
    assert_eq!(
      named(&["pi", "--model", "github-copilot/gpt-6-luna:low"]).as_deref(),
      Some("gpt-6-luna")
    );
    assert_eq!(
      named(&["gemini", "--model=gemini-4-pro"]).as_deref(),
      Some("gemini-4-pro")
    );
    assert_eq!(named(&["codex", "-m"]), None);
  }

  #[test]
  fn claude_codes_model_is_the_last_one_that_answered() {
    let config = Scratch::new("claude");
    config.write(
      "sessions/7.json",
      &[json!({"sessionId": "s1", "cwd": "/work"})],
    );
    let answer = |model: &str, side: bool| json!({"type": "assistant", "isSidechain": side, "message": {"model": model}});
    config.write(
      "projects/-work/s1.jsonl",
      &[
        answer("claude-sonnet-5-6", false),
        answer("claude-opus-5-6", false),
        answer("claude-haiku-5-5", true),
        answer("<synthetic>", false),
        json!({"type": "user", "message": {"content": "hi"}}),
      ],
    );
    let model = probe(&terminal("t1", &["claude"], Some(("claude", &["claude"]))));
    let session = model.claude_session(&config.0).expect("PID record matches");
    let file = open_session_file(&session).expect("session file");
    assert_eq!(
      last_in(file, claude_line).as_deref(),
      Some("claude-opus-5-6")
    );
  }

  #[test]
  fn claude_ignores_a_pid_record_from_a_different_folder() {
    let config = Scratch::new("claude-stale-pid");
    config.write(
      "sessions/7.json",
      &[json!({"sessionId": "s1", "cwd": "/other"})],
    );
    config.write(
      "projects/-other/s1.jsonl",
      &[json!({"type": "assistant", "message": {"model": "not-this-model"}})],
    );
    let model = probe(&terminal("t1", &["claude"], Some(("claude", &["claude"]))));
    assert_eq!(model.claude_session(&config.0), None);
  }

  #[test]
  fn codexs_model_is_from_the_session_of_the_terminals_folder() {
    let config = Scratch::new("codex");
    let session = |cwd: &str, model: &str| {
      [
        json!({"type": "session_meta", "payload": {"cwd": cwd}}),
        json!({"type": "turn_context", "payload": {"cwd": cwd, "model": model}}),
        json!({"type": "event_msg", "payload": {"type": "token_count"}}),
      ]
    };
    config.write(
      "sessions/2026/12/22/rollout-a.jsonl",
      &session("/work", "gpt-6.2-sol"),
    );
    config.write(
      "sessions/2026/12/23/rollout-b.jsonl",
      &session("/other", "gpt-6-luna"),
    );
    let model = probe(&terminal("t1", &["codex"], None));
    assert_eq!(model.codex_model(&config.0).as_deref(), Some("gpt-6.2-sol"));
  }

  #[test]
  fn pis_model_is_the_latest_choice_or_answer() {
    let config = Scratch::new("pi");
    config.write(
      "sessions/--work--/s1.jsonl",
      &[
        json!({"type": "session", "cwd": "/work"}),
        json!({"type": "model_change", "modelId": "gpt-6-luna"}),
        json!({"type": "message", "message": {"role": "assistant", "model": "gpt-6-luna"}}),
        json!({"type": "model_change", "modelId": "claude-opus-5-6"}),
        json!({"type": "message", "message": {"role": "user"}}),
      ],
    );
    let alone = probe(&terminal("t1", &["pi"], None));
    assert_eq!(
      alone.pi_model(&config.0).as_deref(),
      Some("claude-opus-5-6")
    );
  }

  #[test]
  fn pi_does_not_read_an_explicit_session_path_or_guess_a_session() {
    let config = Scratch::new("pi-explicit");
    let line = json!({"type": "model_change", "modelId": "not-this-model"});
    config.write("external.jsonl", std::slice::from_ref(&line));
    config.write(
      "sessions/--work--/unrelated.jsonl",
      &[json!({"type": "session", "cwd": "/work"}), line],
    );
    let explicit = config.0.join("external.jsonl");
    let explicit = explicit.to_str().expect("UTF-8 temp path");
    let argv = ["pi", "--session", explicit];
    let model = probe(&terminal("t1", &argv, None));
    assert_eq!(model.pi_model(&config.0), None);
    assert_eq!(model.model(&Model::default()).name(), None);
    let wrapper = probe(&terminal("t1", &argv, Some(("pi", &["pi"]))));
    assert_eq!(wrapper.pi_model(&config.0), None);
    let override_model = probe(&terminal(
      "t1",
      &["pi", "--session", explicit, "--model", "launch-model"],
      None,
    ));
    assert_eq!(
      override_model.model(&Model::default()).name(),
      Some("launch-model")
    );
  }

  #[test]
  fn an_empty_foreground_command_keeps_the_same_agents_launch_model() {
    let opencode = terminal(
      "t1",
      &["opencode", "--model", "launch-model"],
      Some(("opencode", &[])),
    );
    assert_eq!(
      probe(&opencode).model(&Model::default()).name(),
      Some("launch-model")
    );
  }

  #[test]
  fn fresh_sessions_do_not_identify_which_agent_in_a_shared_folder_wrote_them() {
    let config = Scratch::new("shared");
    config.write(
      "sessions/--work--/pi.jsonl",
      &[
        json!({"type": "session", "cwd": "/work"}),
        json!({"type": "model_change", "modelId": "pi-model"}),
      ],
    );
    config.write(
      "sessions/2026/12/22/rollout.jsonl",
      &[
        json!({"type": "session_meta", "payload": {"cwd": "/work"}}),
        json!({"type": "turn_context", "payload": {"model": "codex-model"}}),
      ],
    );
    let mut both = [
      terminal("t1", &["pi"], None),
      terminal("t2", &["pi"], None),
      terminal("t3", &["codex"], None),
      terminal("t4", &["codex"], None),
    ];
    let pi = Probe::of(&both[0], &both).expect("pi runs in it");
    let codex = Probe::of(&both[2], &both).expect("codex runs in it");
    assert_eq!(pi.pi_model(&config.0), None);
    assert_eq!(codex.codex_model(&config.0), None);

    both[1].state = TerminalState::Finished;
    both[3].state = TerminalState::Finished;
    let mut surviving_pi = Probe::of(&both[0], &both).expect("pi is still running");
    let mut surviving_codex = Probe::of(&both[2], &both).expect("codex is still running");
    surviving_pi.keep_folder_ambiguity(&pi);
    surviving_codex.keep_folder_ambiguity(&codex);
    assert_eq!(surviving_pi.pi_model(&config.0), None);
    assert_eq!(surviving_codex.codex_model(&config.0), None);
  }

  #[test]
  fn probe_identity_changes_with_process_session_or_folder_ownership() {
    let launch = ["pi", "--session=one"];
    let mut running = terminal("t1", &launch, Some(("pi", &launch)));
    let original = probe(&running);
    let foreground = running
      .foreground
      .as_mut()
      .expect("pi is in the foreground");
    foreground.pid += 1;
    let restarted = probe(&running);
    assert_ne!(original, restarted);
    let foreground = running
      .foreground
      .as_mut()
      .expect("pi is in the foreground");
    foreground.argv[1] = "--session=two".into();
    let resumed = probe(&running);
    assert_ne!(restarted, resumed);
    let mut peer = terminal("t2", &["pi"], None);
    peer.state = TerminalState::Finished;
    let terminals = [running.clone(), peer.clone()];
    assert_eq!(Probe::of(&running, &terminals), Some(resumed.clone()));
    peer.state = TerminalState::Live;
    assert_ne!(Probe::of(&running, &[running.clone(), peer]), Some(resumed));
  }

  #[cfg(unix)]
  #[test]
  fn pi_ignores_symlinks_in_its_session_folder() {
    let config = Scratch::new("pi-symlink");
    config.write(
      "external.jsonl",
      &[
        json!({"type": "session", "cwd": "/work"}),
        json!({"type": "model_change", "modelId": "not-this-model"}),
      ],
    );
    let folder = config.0.join("sessions/--work--");
    std::fs::create_dir_all(&folder).expect("make session folder");
    std::os::unix::fs::symlink(config.0.join("external.jsonl"), folder.join("link.jsonl"))
      .expect("make session link");
    let model = probe(&terminal("t1", &["pi"], None));
    assert_eq!(model.pi_model(&config.0), None);
  }

  #[test]
  fn only_the_same_verified_session_retains_its_latest_model() {
    let first = PathBuf::from("first.jsonl");
    let second = PathBuf::from("second.jsonl");
    let previous = Model {
      name: Some("claude-opus-5-6".into()),
      session: Some(first.clone()),
    };
    assert_eq!(
      retained_model(Some(&first), &previous).as_deref(),
      Some("claude-opus-5-6")
    );
    assert_eq!(retained_model(Some(&second), &previous), None);
    let guessed = Model {
      session: None,
      ..previous
    };
    assert_eq!(retained_model(None, &guessed), None);
  }

  #[test]
  fn opencodes_model_comes_from_its_command_line() {
    let model = probe(&terminal(
      "t1",
      &["opencode", "--model=provider/kimi-k3"],
      None,
    ));
    assert_eq!(model.model(&Model::default()).name(), Some("kimi-k3"));
    let implicit = probe(&terminal("t2", &["opencode"], None));
    assert_eq!(implicit.model(&Model::default()).name(), None);
  }
}
