mod shell;

use std::collections::VecDeque;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::{
        Constraint::{Fill, Length},
        Layout, Margin, Rect,
    },
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{Block, Paragraph},
};

use crate::locale::ComputerStrings;

use self::shell::{Action, Program};

const HISTORY_LINES: usize = 64;
const HISTORY_REPORT_LINES: usize = 20;
const INPUT_BYTES: usize = 56;

enum Entry {
    Command(String),
    Output(String),
}

#[derive(Default)]
struct Console {
    input: String,
    entries: VecDeque<Entry>,
    commands: VecDeque<String>,
    submitted: usize,
}

impl Console {
    fn record(&mut self, input: String) {
        if !input.trim().is_empty() {
            if self.commands.len() == HISTORY_LINES {
                self.commands.pop_front();
            }
            self.commands.push_back(input.clone());
            self.submitted += 1;
        }
        self.push(Entry::Command(input));
    }

    fn print(&mut self, output: &str) {
        for line in output.split('\n') {
            self.push(Entry::Output(line.to_owned()));
        }
    }

    fn print_history(&mut self) {
        let skip = self.commands.len().saturating_sub(HISTORY_REPORT_LINES);
        let start = self.submitted - self.commands.len() + 1;
        let history: Vec<_> = self
            .commands
            .iter()
            .enumerate()
            .skip(skip)
            .map(|(index, command)| format!("{:>5}  {command}", start + index))
            .collect();
        for line in history {
            self.push(Entry::Output(line));
        }
    }

    fn push(&mut self, entry: Entry) {
        if self.entries.len() == HISTORY_LINES {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    fn draw(&self, frame: &mut Frame, area: Rect, prompt: &str, base: Style, accent: Style) {
        let history_rows = usize::from(area.height.saturating_sub(1));
        let history = self
            .entries
            .iter()
            .skip(self.entries.len().saturating_sub(history_rows));
        let mut lines: Vec<_> = history
            .map(|entry| match entry {
                Entry::Command(command) => Line::from(vec![
                    Span::styled(prompt, accent),
                    Span::raw(command.as_str()),
                ]),
                Entry::Output(output) => Line::raw(output),
            })
            .collect();
        lines.push(Line::from(vec![
            Span::styled(prompt, accent),
            Span::raw(self.input.as_str()),
            Span::styled("█", accent),
        ]));
        frame.render_widget(Paragraph::new(Text::from(lines)).style(base), area);
    }
}

#[derive(Default)]
pub(super) struct ComputerScreen {
    shell: Console,
    programs: Vec<(Program, Console)>,
    // Номер 0 зарезервирован для оболочки. Программы получают номера в порядке запуска.
    tab: usize,
    disk_present: bool,
}

impl ComputerScreen {
    pub(super) fn open(&mut self, disk_present: bool) {
        *self = Self {
            disk_present,
            ..Self::default()
        };
    }

    pub(super) fn handle_key(&mut self, key: KeyEvent, strings: &ComputerStrings) {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'C' | 'с' | 'С'))
        {
            self.console_mut().input.clear();
            return;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
        {
            return;
        }
        let count = self.programs.len() + 1;
        match key.code {
            KeyCode::Tab if !key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.tab = (self.tab + 1) % count;
            }
            KeyCode::Tab | KeyCode::BackTab => self.tab = (self.tab + count - 1) % count,
            KeyCode::Enter => self.submit(strings),
            KeyCode::Backspace => {
                self.console_mut().input.pop();
            }
            KeyCode::Char(character) if !character.is_control() => {
                let input = &mut self.console_mut().input;
                if input.len() + character.len_utf8() <= INPUT_BYTES {
                    input.push(character);
                }
            }
            _ => {}
        }
    }

    fn console_mut(&mut self) -> &mut Console {
        match self.tab {
            0 => &mut self.shell,
            tab => &mut self.programs[tab - 1].1,
        }
    }

    fn submit(&mut self, strings: &ComputerStrings) {
        let console = self.console_mut();
        let input = std::mem::take(&mut console.input);
        let action = shell::run(&input, strings);
        console.record(input);
        match action {
            Action::None => {}
            Action::Print(output) => console.print(&output),
            Action::Launch(program) => self.launch(program, strings),
            Action::History => console.print_history(),
            Action::Clear => console.entries.clear(),
        }
    }

    fn launch(&mut self, program: Program, strings: &ComputerStrings) {
        let index = if let Some(index) = self.programs.iter().position(|(open, _)| *open == program)
        {
            index
        } else {
            self.programs.push((program, Console::default()));
            self.programs.len() - 1
        };
        let disk = if self.disk_present {
            &strings.disk_present
        } else {
            &strings.disk_absent
        };
        self.programs[index]
            .1
            .print(&program.labels(strings).output.replace("{disk}", disk));
        self.tab = index + 1;
    }

    pub(super) fn draw(&self, frame: &mut Frame, strings: &ComputerStrings) {
        let background = Color::Rgb(11, 17, 28);
        let foreground = Color::Rgb(214, 223, 237);
        let blue = Color::Rgb(135, 207, 236);
        let base = Style::new().fg(foreground).bg(background);
        let accent = Style::new().fg(blue).bold();
        let selected = Style::new().fg(background).bg(blue).bold();

        let area = frame.area();
        let [console, status] = Layout::vertical([Fill(1), Length(1)]).areas(area);
        let [strip, session] = Layout::horizontal([Fill(1), Length(24)]).areas(status);
        frame.render_widget(Block::default().style(base), area);
        frame.render_widget(Block::default().style(selected), status);

        let names = std::iter::once(strings.shell.as_str()).chain(
            self.programs
                .iter()
                .map(|(program, _)| program.labels(strings).name.as_str()),
        );
        let tabs = names.enumerate().map(|(index, name)| {
            let (mark, style) = if index == self.tab {
                ("*", base.bold())
            } else {
                ("", selected)
            };
            Span::styled(format!(" {index}:{name}{mark} "), style)
        });
        frame.render_widget(Line::from_iter(tabs), strip);
        frame.render_widget(
            Line::styled(format!("[{}] ", strings.session), selected).right_aligned(),
            session,
        );
        let active = match self.tab {
            0 => &self.shell,
            tab => &self.programs[tab - 1].1,
        };
        active.draw(
            frame,
            console.inner(Margin::new(3, 2)),
            &shell::prompt(strings),
            base,
            accent,
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::locale::Strings;

    fn press(screen: &mut ComputerScreen, code: KeyCode, labels: &ComputerStrings) {
        screen.handle_key(KeyEvent::new(code, KeyModifiers::NONE), labels);
    }

    fn submit(screen: &mut ComputerScreen, input: &str, labels: &ComputerStrings) {
        for character in input.chars() {
            press(screen, KeyCode::Char(character), labels);
        }
        press(screen, KeyCode::Enter, labels);
    }

    #[test]
    fn shell_lists_programs_separately_and_reuses_their_tabs()
    -> Result<(), Box<dyn std::error::Error>> {
        let strings: Strings = toml::from_str(include_str!("../../locales/ru.toml"))?;
        let mut labels = strings.computer;
        labels.archive.name = "Накопители".into();
        let mut screen = ComputerScreen::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 30))?;
        let mut render = |screen: &ComputerScreen| -> Result<String, std::convert::Infallible> {
            terminal.draw(|frame| screen.draw(frame, &labels))?;
            Ok(terminal
                .backend()
                .buffer()
                .content()
                .chunks(120)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n"))
        };

        screen.open(true);
        let initial = render(&screen)?;
        assert!(initial.contains("0:Оболочка*"));
        assert!(!initial.contains("Накопители"));
        submit(&mut screen, "help", &labels);
        let help = render(&screen)?;
        for name in [
            "help", "ls", "pwd", "whoami", "hostname", "echo", "history", "clear",
        ] {
            assert!(
                help.lines()
                    .any(|line| line.trim_start().starts_with(&format!("{name} "))),
                "{name}"
            );
        }
        for program in ["sysinfo", "linkstat", "lsblk"] {
            assert!(!help.contains(program));
        }

        submit(&mut screen, "ls /bin", &labels);
        let list = render(&screen)?;
        for program in ["sysinfo", "linkstat", "lsblk"] {
            assert!(list.lines().any(|line| line.trim() == program));
        }
        submit(&mut screen, "lsblk", &labels);
        assert!(render(&screen)?.contains("1:Накопители*"));
        assert!(render(&screen)?.contains(&labels.disk_present));
        press(&mut screen, KeyCode::Char('e'), &labels);
        press(&mut screen, KeyCode::BackTab, &labels);
        assert!(!render(&screen)?.contains("ops@comms:/bin$ e█"));
        submit(&mut screen, "lsblk", &labels);
        let reopened = render(&screen)?;
        assert_eq!(reopened.matches("1:Накопители*").count(), 1);
        assert!(!reopened.contains("2:Накопители"));
        assert!(reopened.contains("ops@comms:/bin$ e█"));
        Ok(())
    }

    #[test]
    fn clear_keeps_the_command_history() -> Result<(), Box<dyn std::error::Error>> {
        let strings: Strings = toml::from_str(include_str!("../../locales/ru.toml"))?;
        let mut screen = ComputerScreen::default();
        submit(
            &mut screen,
            r#"echo "two  words" 'and others' escaped\ space"#,
            &strings.computer,
        );
        assert!(matches!(
            screen.shell.entries.back(),
            Some(Entry::Output(output)) if output == "two  words and others escaped space"
        ));
        submit(&mut screen, "clear", &strings.computer);
        assert!(screen.shell.entries.is_empty());
        submit(&mut screen, "history", &strings.computer);
        assert!(matches!(
            screen.shell.entries.get(1),
            Some(Entry::Output(line)) if line.contains("1  echo")
        ));
        Ok(())
    }
}
