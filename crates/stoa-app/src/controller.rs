use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use stoa_engine::{Engine, Error, Installation, Job, Removed, Settings, Step, catalog::App};
use stoa_ui::{Command, Event, Kind, Local, Look, Purpose, Row, Ui, Work};

const PROGRESS_EVERY: Duration = Duration::from_millis(50);

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
struct Sink {
    events: Sender<Event>,
    wake: Wake,
}

impl Sink {
    fn send(&self, event: Event) {
        if self.events.send(event).is_ok() {
            (self.wake)();
        }
    }
}

pub struct Controller {
    engine: Arc<Engine>,
    sink: Sink,
    events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    unfinished: Vec<JoinHandle<()>>,
}

impl Controller {
    pub fn start(engine: Engine, wake: Wake) -> Self {
        let (sender, events) = channel();
        let controller = Self {
            engine: Arc::new(engine),
            sink: Sink {
                events: sender,
                wake,
            },
            events,
            cancel: Arc::default(),
            unfinished: Vec::new(),
        };
        controller.spawn(|engine, sink| {
            send_local(engine, sink);
            if engine.settings().auto_check && engine.check_is_due() {
                check(engine, sink);
            }
        });
        controller
    }

    pub fn first_events(&self, ui: &mut Ui, limit: Duration) {
        if let Ok(event) = self.events.recv_timeout(limit) {
            ui.handle(event);
        }
    }

    pub fn deliver(&self, ui: &mut Ui) -> bool {
        let mut any = false;
        for event in self.events.try_iter() {
            ui.handle(event);
            any = true;
        }
        any
    }

    pub fn run(&mut self, command: Command) {
        match command {
            Command::Close | Command::Restart(_) => {}
            Command::Cancel => self.cancel.store(true, Ordering::Relaxed),
            Command::Start(work) => self.start_job(*work),
            Command::Check => {
                self.spawn(check);
            }
            Command::Look(purpose, apps) => {
                self.spawn(move |engine, sink| {
                    let looks = apps.iter().map(|app| look(engine, app, purpose)).collect();
                    sink.send(Event::Looked(purpose, looks));
                });
            }
            Command::Open(app) => self.attempt(move |engine| engine.open(&app)),
            Command::OpenLink(url) => self.attempt(move |engine| engine.open_link(&url)),
            Command::OpenLog(log) => self.attempt(move |engine| engine.open_file(&log)),
            Command::RemoveOld(old) => self.must_finish(move |engine, sink| {
                let removed = engine
                    .lock()
                    .and_then(|lock| engine.remove_old(&lock, &old));
                send_local(engine, sink);
                if let Err(e) = removed {
                    sink.send(Event::Problem(e));
                }
            }),
            Command::SetAutoCheck(auto_check) => {
                self.must_finish(move |engine, sink| {
                    if let Err(e) = engine.save_settings(&Settings { auto_check }) {
                        sink.send(Event::Problem(e));
                    }
                });
            }
        }
    }

    pub fn finish(self) -> Arc<Engine> {
        self.cancel.store(true, Ordering::Relaxed);
        for work in self.unfinished {
            let _ = work.join();
        }
        self.engine
    }

    fn spawn(&self, work: impl FnOnce(&Engine, &Sink) + Send + 'static) -> JoinHandle<()> {
        let (engine, sink) = (Arc::clone(&self.engine), self.sink.clone());
        thread::spawn(move || work(&engine, &sink))
    }

    fn must_finish(&mut self, work: impl FnOnce(&Engine, &Sink) + Send + 'static) {
        self.unfinished.retain(|work| !work.is_finished());
        self.unfinished.push(self.spawn(work));
    }

    fn attempt(&self, work: impl FnOnce(&Engine) -> Result<(), Error> + Send + 'static) {
        self.spawn(move |engine, sink| {
            if let Err(e) = work(engine) {
                sink.send(Event::Problem(e));
            }
        });
    }

    fn start_job(&mut self, work: Work) {
        self.cancel = Arc::default();
        let cancel = Arc::clone(&self.cancel);
        self.must_finish(move |engine, sink| {
            let result = change(engine, sink, &work, &cancel);
            send_local(engine, sink);
            sink.send(Event::Finished(result));
        });
    }
}

fn change(
    engine: &Engine,
    sink: &Sink,
    work: &Work,
    cancel: &AtomicBool,
) -> Result<Removed, Error> {
    let lock = engine.lock()?;
    let mut last: Option<Instant> = None;
    let mut progress = |step: Step| {
        let is_part = matches!(step, Step::Downloading { done, total } if done < total);
        if is_part && last.is_some_and(|at| at.elapsed() < PROGRESS_EVERY) {
            return;
        }
        last = Some(Instant::now());
        sink.send(Event::Progress(step));
    };
    let mut job = Job {
        close_running: work.close_running,
        choices: work.choices.as_deref(),
        cancel,
        progress: &mut progress,
    };
    match work.kind {
        Kind::Install => engine
            .install(&lock, &work.app, &mut job)
            .map(|_| Removed::default()),
        Kind::Uninstall => engine.uninstall(&lock, &work.app, &mut job),
    }
}

fn check(engine: &Engine, sink: &Sink) {
    sink.send(Event::Checking);
    let result = engine.refresh(&AtomicBool::new(false)).map(drop);
    if result.is_ok() {
        send_local(engine, sink);
    }
    sink.send(Event::Checked(result));
}

fn look(engine: &Engine, app: &App, purpose: Purpose) -> Look {
    let running = engine.is_running(app);
    Look {
        id: app.id.clone(),
        running,
        can_close: !running || engine.can_close(app),
        user_data: match purpose {
            Purpose::Uninstall => engine.user_data(app),
            _ => Vec::new(),
        },
    }
}

fn send_local(engine: &Engine, sink: &Sink) {
    let (local, problem) = local(engine);
    sink.send(Event::Local(local));
    if let Some(problem) = problem {
        sink.send(Event::Problem(problem));
    }
}

pub fn local(engine: &Engine) -> (Local, Option<Error>) {
    let apps = engine.cached_catalog().map_or(Vec::new(), |c| c.apps);
    let found: Vec<Result<Installation, Error>> = thread::scope(|scope| {
        let looking: Vec<_> = apps
            .iter()
            .map(|app| scope.spawn(|| engine.inspect(app)))
            .collect();
        let found = looking.into_iter().map(|look| look.join());
        found
            .map(|found| found.unwrap_or(Err(Error::Cancelled)))
            .collect()
    });
    let mut rows = Vec::new();
    let mut own = None;
    let mut problem = None;
    for (app, found) in apps.into_iter().zip(found) {
        match found {
            Ok(found) if app.is_own() => own = Some(Box::new(Row { app, found })),
            Ok(found) => rows.push(Row { app, found }),
            Err(e) => problem = Some(e),
        }
    }
    let local = Local {
        rows,
        own,
        old: engine.old_apps(),
        last_check: engine.last_check(),
        auto_check: engine.settings().auto_check,
    };
    (local, problem)
}
