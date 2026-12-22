//! Fake process trees for tests.

use super::{Context, Exe, Proc};

pub struct FakeSystem {
    pub procs: Vec<Proc>,
    clock: i64,
}

impl FakeSystem {
    pub const SESSION: u32 = 1;

    pub fn new() -> Self {
        let mut s = FakeSystem { procs: vec![], clock: 1000 };
        for (pid, parent, name, session) in
            [(4, 0, "System", 0), (700, 4, "services.exe", 0), (900, 700, "svchost.exe", 0), (1000, 900, "explorer.exe", Self::SESSION)]
        {
            s.add(pid, parent, name).session = session;
        }
        s
    }

    pub fn add(&mut self, pid: u32, parent: u32, name: &str) -> &mut Proc {
        self.add_at(pid, parent, name, &format!(r"C:\Program Files\{}\{name}", name.trim_end_matches(".exe")))
    }

    pub fn add_at(&mut self, pid: u32, parent: u32, name: &str, path: &str) -> &mut Proc {
        self.clock += 10;
        self.procs.push(Proc {
            pid,
            parent,
            exe: Exe::new(name, Some(path.to_string())),
            session: Self::SESSION,
            start: self.clock,
            accessible: true,
            window: false,
            ram: 0,
            cpu: 0.0,
            gpu: 0.0,
            vram: 0,
        });
        self.procs.last_mut().unwrap()
    }

    pub fn ctx(own_pid: u32, games: &[u32]) -> Context {
        Context { session: Self::SESSION, own_pid, games: games.iter().copied().collect() }
    }
}
