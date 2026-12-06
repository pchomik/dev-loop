mod ipc;
mod style;

use iced::widget::{
    Space, button, checkbox, column, container, pick_list, row, scrollable, text, text_editor,
    text_input, tooltip,
};
use iced::{Center, Color, Element, Fill, Font, Length, Size, Subscription, window};
use ipc::Task;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use style::{Btn, Colors};

const POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq)]
enum UiState {
    New,
    Working,
    Done,
    Action,
    Aborted,
}

impl UiState {
    const ALL: [UiState; 5] = [
        Self::New,
        Self::Working,
        Self::Done,
        Self::Action,
        Self::Aborted,
    ];

    /// Maps dl-serve statuses to the four mockup states. Failed and stopped tasks need the user.
    fn of(status: &str) -> Self {
        match status {
            "running" => Self::Working,
            "done" => Self::Done,
            "waiting_review" | "failed" | "stopped" => Self::Action,
            "aborted" => Self::Aborted,
            _ => Self::New,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Working => "Working",
            Self::Done => "Done",
            Self::Action => "User action",
            Self::Aborted => "Aborted",
        }
    }

    fn color(self) -> Color {
        style::hex(match self {
            Self::New => 0x71717A,
            Self::Working => 0x2563EB,
            Self::Done => 0x16A34A,
            Self::Action => 0xEA580C,
            Self::Aborted => 0xDC2626,
        })
    }
}

impl fmt::Display for UiState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StateFilter {
    All,
    Only(UiState),
}

impl fmt::Display for StateFilter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::All => f.write_str("All states"),
            Self::Only(s) => s.fmt(f),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum ProjectFilter {
    All,
    Only(String),
}

impl fmt::Display for ProjectFilter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::All => f.write_str("All projects"),
            Self::Only(p) => f.write_str(p),
        }
    }
}

/// `--source` values of `dl create`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    None,
    Jira,
    GitHub,
    GitLab,
    File,
}

impl Source {
    const ALL: [Source; 5] = [
        Source::None,
        Source::Jira,
        Source::GitHub,
        Source::GitLab,
        Source::File,
    ];

    fn value(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Jira => Some("jira"),
            Self::GitHub => Some("github"),
            Self::GitLab => Some("gitlab"),
            Self::File => Some("file"),
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.value().unwrap_or("none"))
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Kind {
    Main,
    NewTask,
    Details(String),
    Reject(String),
}

#[derive(Clone, Copy)]
enum Act {
    Start,
    Approve,
    Abort,
}

impl Act {
    fn cmd(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Approve => "approve",
            Self::Abort => "abort",
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    dark: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dark: true }
    }
}

fn settings_file() -> PathBuf {
    ipc::user_home().join(".config/dl-ui/settings.json")
}

fn load_settings() -> Settings {
    fs::read_to_string(settings_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_settings(s: &Settings) {
    let file = settings_file();
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(s) {
        let _ = fs::write(file, text);
    }
}

/// `dl create` arguments, as typed in the New task window.
struct NewTask {
    path: String,
    worktree: bool,
    source: Source,
    issue: String,
    use_file: bool,
    request: text_editor::Content,
    file: String,
    error: Option<String>,
}

impl NewTask {
    fn new() -> Self {
        Self {
            path: String::new(),
            worktree: false,
            source: Source::None,
            issue: String::new(),
            use_file: false,
            request: text_editor::Content::new(),
            file: String::new(),
            error: None,
        }
    }
}

struct App {
    settings: Settings,
    tasks: Vec<Task>,
    error: Option<String>,
    project: ProjectFilter,
    path_filter: String,
    state_filter: StateFilter,
    windows: Vec<(window::Id, Kind)>,
    new_task: NewTask,
    reject_note: text_editor::Content,
}

#[derive(Clone)]
enum Message {
    Tick,
    Loaded(Result<Vec<Task>, String>),
    ProjectPicked(ProjectFilter),
    PathChanged(String),
    StatePicked(StateFilter),
    ResetFilters,
    Act(String, Act),
    Done(Result<(), String>),
    OpenNewTask,
    OpenConfig,
    OpenDetails(String),
    OpenReject(String),
    CloseWindow(window::Id),
    WindowClosed(window::Id),
    SetDark(bool),
    NewPath(String),
    Browse,
    Browsed(Option<PathBuf>),
    NewWorktree(bool),
    NewSource(Source),
    NewIssue(String),
    NewUseFile(bool),
    NewRequestEdit(text_editor::Action),
    NewFile(String),
    NewSubmit,
    Created(Result<String, String>),
    RejectEdit(text_editor::Action),
    RejectSubmit,
}

impl App {
    fn boot() -> (Self, iced::Task<Message>) {
        let settings = load_settings();
        let mut app = Self {
            new_task: NewTask::new(),
            settings,
            tasks: Vec::new(),
            error: None,
            project: ProjectFilter::All,
            path_filter: String::new(),
            state_filter: StateFilter::All,
            windows: Vec::new(),
            reject_note: text_editor::Content::new(),
        };
        let main = app.open(Kind::Main, (1200.0, 760.0));
        (app, iced::Task::batch([main, refresh()]))
    }

    fn colors(&self) -> Colors {
        style::colors(self.settings.dark)
    }

    fn open(&mut self, kind: Kind, (w, h): (f32, f32)) -> iced::Task<Message> {
        let (id, task) = window::open(window::Settings {
            size: Size::new(w, h),
            ..Default::default()
        });
        self.windows.push((id, kind));
        task.discard()
    }

    /// Focuses the window of `kind` when it is open. Otherwise opens it.
    fn open_or_focus(&mut self, kind: Kind, size: (f32, f32)) -> iced::Task<Message> {
        match self.windows.iter().find(|(_, k)| *k == kind) {
            Some((id, _)) => window::gain_focus(*id),
            None => self.open(kind, size),
        }
    }

    fn window_of(&self, kind: &Kind) -> Option<window::Id> {
        self.windows
            .iter()
            .find(|(_, k)| k == kind)
            .map(|(id, _)| *id)
    }

    fn update(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::Tick => refresh(),
            Message::Loaded(res) => {
                match res {
                    Ok(tasks) => {
                        self.tasks = tasks;
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e),
                }
                iced::Task::none()
            }
            Message::ProjectPicked(p) => {
                self.project = p;
                iced::Task::none()
            }
            Message::PathChanged(s) => {
                self.path_filter = s;
                iced::Task::none()
            }
            Message::StatePicked(s) => {
                self.state_filter = s;
                iced::Task::none()
            }
            Message::ResetFilters => {
                self.project = ProjectFilter::All;
                self.path_filter.clear();
                self.state_filter = StateFilter::All;
                iced::Task::none()
            }
            Message::Act(id, act) => {
                ipc::blocking(move || ipc::send(json!({ "cmd": act.cmd(), "id": id })).map(|_| ()))
                    .map(Message::Done)
            }
            Message::Done(res) => {
                if let Err(e) = res {
                    self.error = Some(e);
                }
                refresh()
            }
            Message::OpenNewTask => {
                if let Some(id) = self.window_of(&Kind::NewTask) {
                    return window::gain_focus(id);
                }
                self.new_task = NewTask::new();
                self.open(Kind::NewTask, (560.0, 620.0))
            }
            Message::OpenConfig => {
                if let Err(e) = open_config() {
                    self.error = Some(e);
                }
                iced::Task::none()
            }
            Message::OpenDetails(id) => self.open_or_focus(Kind::Details(id), (560.0, 640.0)),
            Message::OpenReject(id) => {
                // One reject window at a time: it shares `reject_note`.
                let stale: Vec<iced::Task<Message>> = self
                    .windows
                    .iter()
                    .filter(|(_, k)| matches!(k, Kind::Reject(_)))
                    .map(|(w, _)| window::close(*w))
                    .collect();
                self.windows.retain(|(_, k)| !matches!(k, Kind::Reject(_)));
                self.reject_note = text_editor::Content::new();
                let open = self.open(Kind::Reject(id), (520.0, 380.0));
                iced::Task::batch(stale.into_iter().chain([open]))
            }
            Message::CloseWindow(id) => window::close(id),
            Message::WindowClosed(id) => {
                let kind = self
                    .windows
                    .iter()
                    .find(|(w, _)| *w == id)
                    .map(|(_, k)| k.clone());
                self.windows.retain(|(w, _)| *w != id);
                if kind == Some(Kind::Main) {
                    return iced::exit();
                }
                iced::Task::none()
            }
            Message::SetDark(dark) => {
                self.settings.dark = dark;
                save_settings(&self.settings);
                iced::Task::none()
            }
            Message::Browse => iced::Task::future(async {
                rfd::AsyncFileDialog::new()
                    .pick_folder()
                    .await
                    .map(|dir| dir.path().to_path_buf())
            })
            .map(Message::Browsed),
            Message::Browsed(dir) => {
                if let Some(dir) = dir {
                    self.new_task.path = dir.to_string_lossy().into_owned();
                }
                iced::Task::none()
            }
            Message::NewPath(s) => {
                self.new_task.path = s;
                iced::Task::none()
            }
            Message::NewWorktree(on) => {
                self.new_task.worktree = on;
                iced::Task::none()
            }
            Message::NewSource(s) => {
                self.new_task.source = s;
                iced::Task::none()
            }
            Message::NewIssue(s) => {
                self.new_task.issue = s;
                iced::Task::none()
            }
            Message::NewUseFile(on) => {
                self.new_task.use_file = on;
                iced::Task::none()
            }
            Message::NewRequestEdit(action) => {
                self.new_task.request.perform(action);
                iced::Task::none()
            }
            Message::NewFile(s) => {
                self.new_task.file = s;
                iced::Task::none()
            }
            Message::NewSubmit => self.submit_new_task(),
            Message::Created(res) => match res {
                Ok(_) => {
                    let close = self
                        .window_of(&Kind::NewTask)
                        .map(window::close)
                        .unwrap_or_else(iced::Task::none);
                    iced::Task::batch([close, refresh()])
                }
                Err(e) => {
                    self.new_task.error = Some(e);
                    iced::Task::none()
                }
            },
            Message::RejectEdit(action) => {
                self.reject_note.perform(action);
                iced::Task::none()
            }
            Message::RejectSubmit => {
                let Some((win, id)) = self.windows.iter().find_map(|(w, k)| match k {
                    Kind::Reject(id) => Some((*w, id.clone())),
                    _ => None,
                }) else {
                    return iced::Task::none();
                };
                let note = self.reject_note.text().trim().to_string();
                let send = ipc::blocking(move || {
                    ipc::send(json!({ "cmd": "reject", "id": id, "note": note })).map(|_| ())
                })
                .map(Message::Done);
                iced::Task::batch([send, window::close(win)])
            }
        }
    }

    fn submit_new_task(&mut self) -> iced::Task<Message> {
        let form = &mut self.new_task;
        let path = form.path.trim().to_string();
        if path.is_empty() {
            form.error = Some("Give a project path.".into());
            return iced::Task::none();
        }
        let request = if form.use_file {
            let file = form.file.trim();
            match fs::read_to_string(ipc::expand_home(file)) {
                Ok(text) => text,
                Err(e) => {
                    form.error = Some(format!("{file}: {e}"));
                    return iced::Task::none();
                }
            }
        } else {
            form.request.text().trim().to_string()
        };
        if request.is_empty() {
            form.error = Some("Give a request or a file.".into());
            return iced::Task::none();
        }
        let worktree = form.worktree;
        let source = form.source.value().map(str::to_string);
        let issue = Some(form.issue.trim().to_string()).filter(|s| !s.is_empty());
        form.error = None;
        ipc::blocking(move || {
            ipc::create(
                &path,
                worktree,
                source.as_deref(),
                issue.as_deref(),
                &request,
            )
        })
        .map(Message::Created)
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        let c = self.colors();
        let Some((_, kind)) = self.windows.iter().find(|(w, _)| *w == id) else {
            return Space::new().into();
        };
        match kind {
            Kind::Main => self.main_view(c),
            Kind::NewTask => self.new_task_view(c, id),
            Kind::Details(task) => self.details_view(c, id, task),
            Kind::Reject(task) => self.reject_view(c, id, task),
        }
    }

    fn visible(&self) -> Vec<&Task> {
        // dl-serve lists oldest first. Show newest first, like the mockup adds new tasks on top.
        self.tasks
            .iter()
            .rev()
            .filter(|t| match &self.project {
                ProjectFilter::All => true,
                ProjectFilter::Only(p) => t.project() == p,
            })
            .filter(|t| {
                self.path_filter.trim().is_empty()
                    || t.path
                        .to_lowercase()
                        .contains(&self.path_filter.trim().to_lowercase())
            })
            .filter(|t| match self.state_filter {
                StateFilter::All => true,
                StateFilter::Only(s) => UiState::of(&t.status) == s,
            })
            .collect()
    }

    fn main_view(&self, c: Colors) -> Element<'_, Message> {
        let mut projects: Vec<&str> = self.tasks.iter().map(Task::project).collect();
        projects.sort_unstable();
        projects.dedup();
        let mut project_options = vec![ProjectFilter::All];
        project_options.extend(
            projects
                .into_iter()
                .map(|p| ProjectFilter::Only(p.to_string())),
        );
        let state_options = std::iter::once(StateFilter::All)
            .chain(UiState::ALL.map(StateFilter::Only))
            .collect::<Vec<_>>();

        let header = row![
            row![
                container(text("DL").size(12).color(c.on_accent))
                    .padding([6, 8])
                    .style(style::boxed(c.accent, None, 6.0)),
                text("Dev Loop").size(22).color(c.text),
            ]
            .spacing(12)
            .align_y(Center),
            Space::new().width(Fill),
            pick_list(
                project_options,
                Some(self.project.clone()),
                Message::ProjectPicked
            )
            .width(160)
            .style(style::pick(c)),
            text_input("Filter path...", &self.path_filter)
                .on_input(Message::PathChanged)
                .width(230)
                .style(style::input(c)),
            pick_list(state_options, Some(self.state_filter), Message::StatePicked)
                .width(150)
                .style(style::pick(c)),
            button(text("New task").size(13))
                .on_press(Message::OpenNewTask)
                .padding([6, 12])
                .style(style::btn(c, Btn::Primary)),
            button(text(if self.settings.dark { "Light" } else { "Dark" }).size(13))
                .on_press(Message::SetDark(!self.settings.dark))
                .padding([6, 12])
                .style(style::btn(c, Btn::Secondary)),
            button(text("Settings").size(13))
                .on_press(Message::OpenConfig)
                .padding([6, 12])
                .style(style::btn(c, Btn::Secondary)),
        ]
        .spacing(8)
        .align_y(Center);

        let heading = |label: &str, portion: u16| {
            text(label.to_uppercase())
                .size(11)
                .color(c.muted)
                .width(Length::FillPortion(portion))
        };
        let head = row![
            heading("Project", 3),
            heading("Path", 4),
            heading("Loops", 4),
            text("ACTIONS")
                .size(11)
                .color(c.muted)
                .width(Length::Shrink),
        ]
        .spacing(16)
        .padding([4, 16]);

        let visible = self.visible();
        let body: Element<'_, Message> = if visible.is_empty() {
            let (msg, reset) = if self.tasks.is_empty() {
                ("No tasks yet. Create one with New task.", false)
            } else {
                ("No tasks match the current filters.", true)
            };
            let mut items = column![text(msg).size(14).color(c.text)]
                .spacing(12)
                .align_x(Center);
            if reset {
                items = items.push(
                    button(text("Reset filters").size(13))
                        .on_press(Message::ResetFilters)
                        .padding([6, 12])
                        .style(style::btn(c, Btn::Secondary)),
                );
            }
            container(items)
                .width(Fill)
                .padding(40)
                .center_x(Fill)
                .style(style::boxed(c.card, Some(c.border), 8.0))
                .into()
        } else {
            scrollable(column(visible.into_iter().map(|t| self.task_row(c, t))).spacing(8))
                .height(Fill)
                .into()
        };

        let legend = row(UiState::ALL.map(|s| {
            row![
                container(Space::new())
                    .width(10)
                    .height(10)
                    .style(style::boxed(s.color(), None, 2.0)),
                text(s.label()).size(12).color(c.muted),
            ]
            .spacing(6)
            .align_y(Center)
            .into()
        }))
        .spacing(16);
        let shown = self.visible().len();
        let count = format!("{shown} {}", if shown == 1 { "task" } else { "tasks" });
        let mut status = row![].spacing(12).align_y(Center);
        if let Some(e) = &self.error {
            status = status.push(text(e.as_str()).size(12).color(c.danger));
        }
        let footer = row![
            legend,
            Space::new().width(Fill),
            status,
            text(count).size(12).color(c.muted).font(Font::MONOSPACE)
        ]
        .spacing(16)
        .align_y(Center);

        container(column![header, head, body, footer].spacing(12))
            .padding(24)
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style {
                background: Some(c.bg.into()),
                text_color: Some(c.text),
                ..Default::default()
            })
            .into()
    }

    fn task_row<'a>(&self, c: Colors, t: &'a Task) -> Element<'a, Message> {
        let state = UiState::of(&t.status);
        let can_start = matches!(t.status.as_str(), "new" | "failed" | "stopped" | "aborted");
        let can_approve = t.status == "waiting_review";
        let can_abort = !matches!(t.status.as_str(), "done" | "aborted");

        let first = if can_approve {
            button(text("Approve").size(13)).on_press(Message::Act(t.id.clone(), Act::Approve))
        } else {
            button(text("Start").size(13))
                .on_press_maybe(can_start.then(|| Message::Act(t.id.clone(), Act::Start)))
        };
        let actions = row![
            first.padding([4, 10]).style(style::btn(c, Btn::Primary)),
            button(text("Reject").size(13))
                .on_press_maybe(can_approve.then(|| Message::OpenReject(t.id.clone())))
                .padding([4, 10])
                .style(style::btn(c, Btn::Secondary)),
            button(text("Abort").size(13))
                .on_press_maybe(can_abort.then(|| Message::Act(t.id.clone(), Act::Abort)))
                .padding([4, 10])
                .style(style::btn(c, Btn::Danger)),
            button(text("Details").size(13))
                .on_press(Message::OpenDetails(t.id.clone()))
                .padding([4, 10])
                .style(style::btn(c, Btn::Secondary)),
        ]
        .spacing(4);

        let loop_text = if state == UiState::New && t.status == "new" {
            "-".to_string()
        } else {
            format!("{} ×{} · {}", t.loop_name, t.iteration, t.step)
        };
        let project = column![
            text(t.project()).size(15).color(c.text),
            text(
                t.short_description
                    .clone()
                    .unwrap_or_else(|| format!("#{}", t.id))
            )
            .size(11)
            .color(c.muted),
        ]
        .spacing(2)
        .width(Length::FillPortion(3));
        let tip = if t.status == "new" {
            "new".to_string()
        } else {
            format!("{loop_text}\n{}", t.status)
        };
        let icon = container(Space::new())
            .width(12)
            .height(12)
            .style(style::boxed(state.color(), None, 3.0));
        let loops = container(
            tooltip(
                icon,
                container(text(tip).size(12).font(Font::MONOSPACE))
                    .padding(6)
                    .style(style::boxed(c.card, Some(c.border), 6.0)),
                tooltip::Position::Top,
            )
            .gap(4),
        )
        .width(Length::FillPortion(4));

        let line = row![
            container(Space::new())
                .width(4)
                .height(40)
                .style(style::boxed(state.color(), None, 2.0)),
            project,
            text(t.path.as_str())
                .size(12)
                .color(c.muted)
                .font(Font::MONOSPACE)
                .width(Length::FillPortion(4)),
            loops,
            actions,
        ]
        .spacing(16)
        .align_y(Center);

        container(line)
            .padding([10, 16])
            .width(Fill)
            .style(style::boxed(c.card, Some(c.border), 8.0))
            .into()
    }

    fn new_task_view(&self, c: Colors, id: window::Id) -> Element<'_, Message> {
        let f = &self.new_task;
        let mode = row![
            button(text("Request").size(13))
                .on_press(Message::NewUseFile(false))
                .padding([4, 10])
                .style(style::btn(
                    c,
                    if f.use_file {
                        Btn::Secondary
                    } else {
                        Btn::Primary
                    }
                )),
            button(text("File").size(13))
                .on_press(Message::NewUseFile(true))
                .padding([4, 10])
                .style(style::btn(
                    c,
                    if f.use_file {
                        Btn::Primary
                    } else {
                        Btn::Secondary
                    }
                )),
        ]
        .spacing(4);
        let input_box: Element<'_, Message> = if f.use_file {
            text_input("feature.md", &f.file)
                .on_input(Message::NewFile)
                .style(style::input(c))
                .into()
        } else {
            text_editor(&f.request)
                .placeholder("Describe the feature to build")
                .on_action(Message::NewRequestEdit)
                .height(140)
                .style(style::editor(c))
                .into()
        };
        let mut body = column![
            field(
                c,
                "Project path (--path)",
                row![
                    text_input("~/workspace/my-app", &f.path)
                        .on_input(Message::NewPath)
                        .style(style::input(c))
                        .width(Fill),
                    button(text("Browse...").size(13))
                        .on_press(Message::Browse)
                        .padding([6, 12])
                        .style(style::btn(c, Btn::Secondary)),
                ]
                .spacing(8)
                .align_y(Center)
                .into()
            ),
            checkbox(f.worktree)
                .label("Run in its own git worktree (--create-worktree)")
                .on_toggle(Message::NewWorktree)
                .text_size(13),
            row![
                field(
                    c,
                    "Source (--source)",
                    pick_list(Source::ALL, Some(f.source), Message::NewSource)
                        .style(style::pick(c))
                        .into()
                ),
                field(
                    c,
                    "Issue (--issue)",
                    text_input("PROJ-123 or 42", &f.issue)
                        .on_input(Message::NewIssue)
                        .style(style::input(c))
                        .into()
                ),
            ]
            .spacing(12),
            column![label(c, "Input (--request or --file)"), mode].spacing(6),
            input_box,
        ]
        .spacing(14);
        if let Some(e) = &f.error {
            body = body.push(text(e.as_str()).size(13).color(c.danger));
        }
        let footer = row![
            Space::new().width(Fill),
            button(text("Cancel").size(13))
                .on_press(Message::CloseWindow(id))
                .padding([6, 12])
                .style(style::btn(c, Btn::Secondary)),
            button(text("Create task").size(13))
                .on_press(Message::NewSubmit)
                .padding([6, 14])
                .style(style::btn(c, Btn::Primary)),
        ]
        .spacing(8);
        frame(
            c,
            "Add new task",
            "Create a new project task. Same options as dl create.",
            body.into(),
            footer.into(),
        )
    }

    fn details_view(&self, c: Colors, id: window::Id, task_id: &str) -> Element<'_, Message> {
        let footer = row![
            Space::new().width(Fill),
            button(text("Close").size(13))
                .on_press(Message::CloseWindow(id))
                .padding([6, 14])
                .style(style::btn(c, Btn::Primary)),
        ];
        let Some(t) = self.tasks.iter().find(|t| t.id == task_id) else {
            return frame(
                c,
                "Task details",
                task_id,
                text("Task not found. It may have been removed.")
                    .size(14)
                    .color(c.text)
                    .into(),
                footer.into(),
            );
        };
        let state = UiState::of(&t.status);
        let or_dash = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".into());
        let body = column![
            row![
                container(Space::new())
                    .width(12)
                    .height(12)
                    .style(style::boxed(state.color(), None, 3.0)),
                text(format!("{} ({})", state.label(), t.status))
                    .size(14)
                    .color(c.text),
            ]
            .spacing(8)
            .align_y(Center),
            detail(c, "Loop", format!("{} ×{}", t.loop_name, t.iteration)),
            detail(c, "Step", t.step.clone()),
            detail(c, "Issue", or_dash(&t.issue)),
            detail(c, "Source", or_dash(&t.source)),
            detail(c, "Cost", format!("${:.4}", t.cost)),
            detail(c, "Run time", format_run_time(t.run_secs)),
            detail(c, "Worktree", or_dash(&t.worktree)),
            detail(c, "Message", or_dash(&t.message)),
            detail(c, "Review note", or_dash(&t.review_note)),
            label(c, "Request"),
            container(text(t.request.as_str()).size(13).color(c.text))
                .padding(10)
                .width(Fill)
                .style(style::boxed(c.hover, Some(c.border), 6.0)),
        ]
        .spacing(10);
        frame(
            c,
            t.project(),
            &t.path,
            scrollable(body).height(Fill).into(),
            footer.into(),
        )
    }

    fn reject_view(&self, c: Colors, id: window::Id, task_id: &str) -> Element<'_, Message> {
        let body = column![
            text(format!("Task #{task_id}: what should be fixed?"))
                .size(14)
                .color(c.text),
            text_editor(&self.reject_note)
                .placeholder("Missing error cases, wrong file, ...")
                .on_action(Message::RejectEdit)
                .height(160)
                .style(style::editor(c)),
            small(c, "The note goes to the next development step."),
        ]
        .spacing(12);
        let footer = row![
            Space::new().width(Fill),
            button(text("Cancel").size(13))
                .on_press(Message::CloseWindow(id))
                .padding([6, 12])
                .style(style::btn(c, Btn::Secondary)),
            button(text("Reject").size(13))
                .on_press(Message::RejectSubmit)
                .padding([6, 14])
                .style(style::btn(c, Btn::Danger)),
        ]
        .spacing(8);
        frame(
            c,
            "Reject",
            "Reject the user review step.",
            body.into(),
            footer.into(),
        )
    }

    fn title(&self, id: window::Id) -> String {
        match self.windows.iter().find(|(w, _)| *w == id).map(|(_, k)| k) {
            Some(Kind::Main) | None => "Dev Loop".into(),
            Some(Kind::NewTask) => "Dev Loop - New task".into(),
            Some(Kind::Details(t)) => format!("Dev Loop - Task {t}"),
            Some(Kind::Reject(t)) => format!("Dev Loop - Reject task {t}"),
        }
    }

    fn subscription(_: &Self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(POLL).map(|_| Message::Tick),
            window::close_events().map(Message::WindowClosed),
        ])
    }
}

/// Opens the user config in the default editor. Creates the file when missing.
fn open_config() -> Result<(), String> {
    let file = ipc::user_home().join(".config/dev-loop/config.toml");
    if !file.exists() {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&file, "").map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(&file)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{opener}: {e}"))
}

fn refresh() -> iced::Task<Message> {
    ipc::blocking(ipc::list).map(Message::Loaded)
}

/// Shared window frame: title, subtitle, body, footer.
fn frame<'a>(
    c: Colors,
    title: &str,
    sub: &str,
    body: Element<'a, Message>,
    footer: Element<'a, Message>,
) -> Element<'a, Message> {
    let header = column![
        text(title.to_string()).size(18).color(c.text),
        text(sub.to_string())
            .size(12)
            .color(c.muted)
            .font(Font::MONOSPACE),
    ]
    .spacing(4)
    .padding([16, 24]);
    container(
        column![
            header,
            container(body).padding([8, 24]).width(Fill).height(Fill),
            container(footer)
                .padding([12, 24])
                .width(Fill)
                .style(style::boxed(c.hover, None, 0.0)),
        ]
        .height(Fill),
    )
    .width(Fill)
    .height(Fill)
    .style(move |_| container::Style {
        background: Some(c.card.into()),
        text_color: Some(c.text),
        ..Default::default()
    })
    .into()
}

fn label<'a>(c: Colors, s: &str) -> Element<'a, Message> {
    text(s.to_string()).size(13).color(c.text).into()
}

fn small<'a>(c: Colors, s: &str) -> Element<'a, Message> {
    text(s.to_string()).size(12).color(c.muted).into()
}

fn field<'a>(c: Colors, name: &str, input: Element<'a, Message>) -> Element<'a, Message> {
    column![label(c, name), input].spacing(6).width(Fill).into()
}

fn detail<'a>(c: Colors, name: &str, value: String) -> Element<'a, Message> {
    row![
        text(name.to_string()).size(12).color(c.muted).width(110),
        text(value).size(13).color(c.text).width(Fill),
    ]
    .spacing(8)
    .into()
}

/// `MM:SS` under one hour, `HH:MM` from one hour. Same format as `dl list`.
fn format_run_time(secs: i64) -> String {
    if secs < 3600 {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
    }
}

fn main() -> iced::Result {
    iced::daemon(App::boot, App::update, App::view)
        .title(App::title)
        .theme(|app: &App, _| style::theme(app.settings.dark))
        .subscription(App::subscription)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_map_to_mockup_states() {
        assert!(UiState::of("new") == UiState::New && UiState::of("aborted") == UiState::Aborted);
        assert!(UiState::of("running") == UiState::Working);
        assert!(UiState::of("done") == UiState::Done);
        assert!(
            UiState::of("waiting_review") == UiState::Action
                && UiState::of("failed") == UiState::Action
        );
        assert_eq!(format_run_time(754), "12:34");
        assert_eq!(format_run_time(3723), "01:02");
    }
}
