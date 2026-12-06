use crate::locale::{ComputerProgramStrings, ComputerStrings};

const DIRECTORY: &str = "/bin";
const USER: &str = "ops";
const HOST: &str = "comms";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Program {
    System,
    Link,
    Archive,
}

impl Program {
    const ALL: [Self; 3] = [Self::System, Self::Link, Self::Archive];

    fn name(self) -> &'static str {
        match self {
            Self::System => "sysinfo",
            Self::Link => "linkstat",
            Self::Archive => "lsblk",
        }
    }

    pub(super) fn labels(self, strings: &ComputerStrings) -> &ComputerProgramStrings {
        match self {
            Self::System => &strings.system,
            Self::Link => &strings.link,
            Self::Archive => &strings.archive,
        }
    }
}

#[derive(Clone, Copy)]
enum Builtin {
    Help,
    List,
    Directory,
    User,
    Host,
    Echo,
    History,
    Clear,
}

pub(super) enum Action {
    None,
    Print(String),
    Launch(Program),
    History,
    Clear,
}

pub(super) fn prompt(strings: &ComputerStrings) -> String {
    strings
        .shell_prompt
        .replace("{user}", USER)
        .replace("{host}", HOST)
        .replace("{directory}", DIRECTORY)
}

pub(super) fn run(input: &str, strings: &ComputerStrings) -> Action {
    let Some(words) = split_words(input) else {
        return Action::Print(strings.incomplete_command.clone());
    };
    let Some((name, args)) = words.split_first() else {
        return Action::None;
    };
    let descriptions = &strings.commands;
    let commands = [
        ("help", &descriptions.help, Builtin::Help),
        ("ls", &descriptions.ls, Builtin::List),
        ("pwd", &descriptions.pwd, Builtin::Directory),
        ("whoami", &descriptions.whoami, Builtin::User),
        ("hostname", &descriptions.hostname, Builtin::Host),
        ("echo", &descriptions.echo, Builtin::Echo),
        ("history", &descriptions.history, Builtin::History),
        ("clear", &descriptions.clear, Builtin::Clear),
    ];
    let usage = |command: &str| Action::Print(strings.usage.replace("{command}", command));
    let command = commands.iter().find(|(command, _, _)| command == name);
    if let Some((_, _, builtin)) = command {
        return match (builtin, args) {
            (Builtin::Help, []) => Action::Print(
                commands
                    .iter()
                    .map(|(name, description, _)| format!("{name:<9} {description}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            (Builtin::List, []) => list_programs(),
            (Builtin::List, [path]) if path == DIRECTORY || path == "." => list_programs(),
            (Builtin::List, [path]) if !path.starts_with('-') => {
                Action::Print(strings.missing_directory.replace("{path}", path))
            }
            (Builtin::List, _) => usage("ls [/bin]"),
            (Builtin::Directory, []) => Action::Print(DIRECTORY.into()),
            (Builtin::User, []) => Action::Print(USER.into()),
            (Builtin::Host, []) => Action::Print(HOST.into()),
            (Builtin::Echo, _) => Action::Print(args.join(" ")),
            (Builtin::History, []) => Action::History,
            (Builtin::Clear, []) => Action::Clear,
            _ => usage(name),
        };
    }
    if let Some(program) = Program::ALL
        .into_iter()
        .find(|program| program.name() == name)
    {
        return if args.is_empty() {
            Action::Launch(program)
        } else {
            usage(name)
        };
    }
    Action::Print(strings.unknown_command.replace("{command}", name))
}

fn list_programs() -> Action {
    Action::Print(Program::ALL.map(Program::name).join("\n"))
}

fn split_words(input: &str) -> Option<Vec<String>> {
    let mut chars = input.chars();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    while let Some(character) = chars.next() {
        match (quote, character) {
            (Some(mark), character) if mark == character => quote = None,
            (Some('\''), character) => word.push(character),
            (None, '\'' | '"') => {
                quote = Some(character);
                started = true;
            }
            (None, character) if character.is_ascii_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (_, '\\') => {
                let escaped = chars.next()?;
                if quote.is_some() && !matches!(escaped, '"' | '\\' | '$' | '`') {
                    word.push('\\');
                }
                word.push(escaped);
                started = true;
            }
            (_, character) => {
                word.push(character);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push(word);
    }
    Some(words)
}
