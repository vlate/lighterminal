//! Shell discovery and command parsing shared by terminal hosts.
//!
//! Host-specific detection (reading the registry or WSL distributions on Windows) stays
//! in the application; the pure parsing and candidate rules live here.

/// Shells listed after the default shell on Unix, in display order.
///
/// `sh` and `csh` are listed in `/etc/shells` but rarely used interactively; users can
/// select them through `terminal.shell`.
const UNIX_SHELLS: &[&str] = &["zsh", "bash", "fish", "nu", "pwsh"];

/// Directories searched in addition to `/etc/shells` for package-manager installs.
const UNIX_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];

/// A shell entry in the terminal's shell menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellChoice {
    /// Displayed name.
    pub name: String,
    /// Launch command, with arguments separated by whitespace.
    pub command: String,
}

/// Splits a launch command into program and arguments; quoted parts stay together.
///
/// Backslashes are not escape characters, so Windows paths keep their `\`.
pub fn command_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    // `started`: the current word has begun; empty quotes `""` also count as a word.
    let (mut quoted, mut started) = (false, false);
    for c in command.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if std::mem::take(&mut started) {
                    words.push(std::mem::take(&mut word));
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Quotes `word` if it contains whitespace.
fn quoted(word: &str) -> String {
    if word.contains(char::is_whitespace) {
        format!("\"{word}\"")
    } else {
        word.to_owned()
    }
}

/// Returns the program name of `command`, stripping directories and `.exe`.
fn program_name(command: &str) -> String {
    let words = command_words(command);
    let program = words.first().map_or("", String::as_str);
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    file.strip_suffix(".exe").unwrap_or(file).to_owned()
}

/// Returns available Unix shells from `/etc/shells` and the login shell.
pub fn unix_shells(
    list: &str,
    login: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> Vec<ShellChoice> {
    let listed = list
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'));
    let listed: Vec<&str> = listed.collect();
    let choice = |path: &str| {
        let command = quoted(path);
        ShellChoice {
            name: program_name(&command),
            command,
        }
    };
    let mut shells: Vec<ShellChoice> = login
        .filter(|path| path.starts_with('/') && exists(path))
        .map(choice)
        .into_iter()
        .collect();
    for name in UNIX_SHELLS {
        if shells.iter().any(|shell| shell.name == *name) {
            continue;
        }
        let extra = UNIX_DIRS.iter().map(|dir| format!("{dir}/{name}"));
        let found = (listed.iter().copied())
            .filter(|path| program_name(path) == *name)
            .map(str::to_owned)
            .chain(extra)
            .find(|path| exists(path));
        shells.extend(found.as_deref().map(choice));
    }
    shells
}

/// Script that lists shells on a remote Unix host, run with `sh -c`.
///
/// Arguments are the extra paths from [`remote_candidates`]. Output has one
/// `winc-login:` line and one `winc-shell:` line per executable path.
pub const REMOTE_DETECT: &str = concat!(
    r#"l=$(cat /etc/shells 2>/dev/null); "#,
    r#"s=${SHELL:-$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7)}; "#,
    r#"printf 'winc-login:%s\n' "$s"; "#,
    r#"for p in "$s" $(printf '%s\n' "$l" | grep '^/') "$@"; do "#,
    r#"[ -x "$p" ] && printf 'winc-shell:%s\n' "$p"; done; exit 0"#,
);

/// Returns the arguments for [`REMOTE_DETECT`]: candidate paths outside `/etc/shells`.
pub fn remote_candidates() -> impl Iterator<Item = String> {
    UNIX_DIRS
        .iter()
        .flat_map(|dir| UNIX_SHELLS.iter().map(move |name| format!("{dir}/{name}")))
}

/// Parses the output of [`REMOTE_DETECT`] into menu entries.
pub fn remote_shells(output: &str) -> Vec<ShellChoice> {
    let login = output.lines().find_map(|l| l.strip_prefix("winc-login:"));
    let found = output.lines().filter_map(|l| l.strip_prefix("winc-shell:"));
    let found: Vec<&str> = found.map(str::trim).collect();
    let login = login.map(str::trim).filter(|login| !login.is_empty());
    unix_shells(&found.join("\n"), login, |path| found.contains(&path))
}

/// Returns Windows shells from `has`, a Git Bash path, MSYS2 entries, and WSL distros.
///
/// The first three match the helper's default shell order: `pwsh`, `powershell`, `cmd`.
/// Git Bash is launched as a login, interactive shell (`--login -i`) so it reads
/// `/etc/profile`.
pub fn windows_shells(
    has: impl Fn(&str) -> bool,
    git_bash: Option<&str>,
    msys2: Vec<ShellChoice>,
    distros: &[String],
) -> Vec<ShellChoice> {
    let programs = ["pwsh", "powershell", "cmd"].into_iter();
    let programs = programs.filter(|name| has(&format!("{name}.exe")));
    let programs = programs.map(|name| ShellChoice {
        name: name.to_owned(),
        command: format!("{name}.exe"),
    });
    let git_bash = git_bash.map(|path| ShellChoice {
        name: "Git Bash".to_owned(),
        command: format!("{} --login -i", quoted(path)),
    });
    let distros = distros.iter().map(|distro| ShellChoice {
        name: format!("{distro} (WSL)"),
        command: format!("wsl.exe -d {}", quoted(distro)),
    });
    programs
        .chain(git_bash)
        .chain(msys2)
        .chain(distros)
        .collect()
}

/// Default MSYS2 install directories: `(environment variable, relative path)`.
const MSYS2_DIRS: [(&str, &str); 3] = [
    ("SystemDrive", "msys64"),
    ("SystemDrive", r"tools\msys64"),
    ("UserProfile", r"scoop\apps\msys2\current"),
];

/// MSYS2 shells to list: `(display name, program in /usr/bin)`.
const MSYS2_SHELLS: [(&str, &str); 3] = [
    ("MSYS2", "bash"),
    ("MSYS2 zsh", "zsh"),
    ("MSYS2 fish", "fish"),
];

/// Returns installed MSYS2 shells, launched in the UCRT64 environment in the current dir.
pub fn msys2_shells(
    var: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&str) -> bool,
) -> Vec<ShellChoice> {
    let root = MSYS2_DIRS
        .into_iter()
        .filter_map(|(key, dir)| Some(format!(r"{}\{dir}", var(key)?.trim_end_matches('\\'))))
        .find(|root| exists(&format!(r"{root}\usr\bin\env.exe")));
    let Some(root) = root else {
        return Vec::new();
    };
    let env = quoted(&format!(r"{root}\usr\bin\env.exe"));
    MSYS2_SHELLS
        .into_iter()
        .filter(|(_, program)| exists(&format!(r"{root}\usr\bin\{program}.exe")))
        .map(|(name, program)| ShellChoice {
            name: name.to_owned(),
            command: format!("{env} MSYSTEM=UCRT64 CHERE_INVOKING=1 /usr/bin/{program} --login -i"),
        })
        .collect()
}

/// Default Git for Windows install directories: `(environment variable, relative path)`.
const GIT_DIRS: [(&str, &str); 5] = [
    ("ProgramW6432", "Git"),
    ("ProgramFiles", "Git"),
    ("ProgramFiles(x86)", "Git"),
    ("LocalAppData", r"Programs\Git"),
    ("UserProfile", r"scoop\apps\git\current"),
];

/// Returns the path to Git Bash under a Git for Windows install, or `None`.
///
/// Checks `PATH` for a `cmd` directory containing `git.exe`, then registered install
/// directories, then [`GIT_DIRS`].
pub fn git_bash(
    path: &[String],
    var: impl Fn(&str) -> Option<String>,
    installed: impl IntoIterator<Item = String>,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    let on_path = path.iter().filter_map(|dir| {
        let dir = dir.trim_end_matches('\\');
        let (parent, name) = dir.rsplit_once('\\')?;
        let git = name.eq_ignore_ascii_case("cmd") && exists(&format!(r"{dir}\git.exe"));
        git.then(|| parent.to_owned())
    });
    let defaults = GIT_DIRS
        .into_iter()
        .filter_map(|(key, dir)| Some(format!(r"{}\{dir}", var(key)?)));
    let mut bash = on_path
        .chain(installed)
        .chain(defaults)
        .map(|dir| format!(r"{dir}\bin\bash.exe"));
    bash.find(|bash| exists(bash))
}

/// Returns candidate file paths to check on a remote Windows host.
///
/// `var` reads that host's environment variables. The results are passed to
/// [`remote_windows_shells`] on the remote host.
pub fn remote_windows_candidates(var: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let path = var("PATH").unwrap_or_default();
    let dirs: Vec<&str> = path.split(';').filter(|dir| !dir.is_empty()).collect();
    let mut found = Vec::new();
    for dir in &dirs {
        let dir = dir.trim_end_matches('\\');
        for name in ["pwsh.exe", "powershell.exe", "cmd.exe", "git.exe"] {
            found.push(format!(r"{dir}\{name}"));
        }
        if let Some((parent, _)) = dir.rsplit_once('\\') {
            found.push(format!(r"{parent}\bin\bash.exe"));
        }
    }
    for (key, dir) in GIT_DIRS {
        if let Some(base) = var(key) {
            found.push(format!(r"{base}\{dir}\bin\bash.exe"));
        }
    }
    for (key, dir) in MSYS2_DIRS {
        if let Some(base) = var(key) {
            let root = format!(r"{}\{dir}", base.trim_end_matches('\\'));
            found.push(format!(r"{root}\usr\bin\env.exe"));
            for (_, program) in MSYS2_SHELLS {
                found.push(format!(r"{root}\usr\bin\{program}.exe"));
            }
        }
    }
    found
}

/// Returns shells available on a remote Windows host, using the same rules as local detection.
///
/// WSL distributions are not listed: terminals opened over `ssh` cannot conveniently
/// enter a distro on that host.
pub fn remote_windows_shells(
    var: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&str) -> bool,
) -> Vec<ShellChoice> {
    let path = var("PATH").unwrap_or_default();
    let dirs: Vec<String> = (path.split(';'))
        .filter(|dir| !dir.is_empty())
        .map(|dir| dir.trim_end_matches('\\').to_owned())
        .collect();
    let has = |name: &str| dirs.iter().any(|dir| exists(&format!(r"{dir}\{name}")));
    let git_bash = git_bash(&dirs, &var, [], &exists);
    let msys2 = msys2_shells(&var, &exists);
    windows_shells(has, git_bash.as_deref(), msys2, &[])
}

/// Returns the program path from a launch command, for remote startup.
pub fn program_path(command: &str) -> Option<String> {
    command_words(command).into_iter().next()
}

/// Returns whether a saved shell command is still usable.
///
/// An absolute Unix program path that was uninstalled is rejected so session restore
/// falls back to the default shell instead of failing to start.
pub fn still_usable(command: &str) -> bool {
    let words = command_words(command);
    let program = words.first().map_or("", String::as_str);
    !program.starts_with('/') || cfg!(windows) || std::path::Path::new(program).is_file()
}

/// Returns the display name of a launch command, stripping directories and `.exe`.
pub fn shell_name(command: &str) -> String {
    program_name(command)
}
