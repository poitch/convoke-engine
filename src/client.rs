//! The other end of the engine's own protocol: a connection, for tests and tools.
use crate::desk::framed;
use crate::door::{read, MAGIC, VERSION};
use crate::proto::{self, packet, reply, request::What, Code, Packet, Request, Update};
use crate::wire::dial;
use buffa::Message;
use std::collections::VecDeque;
use std::io::{BufReader, ErrorKind, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// What a connection starts with.
fn hello(key: &str) -> proto::Hello {
    proto::Hello { version: VERSION, key: key.into(), client: "convoke-engine".into(), ..Default::default() }
}

pub struct Caller {
    out: TcpStream,
    from: BufReader<TcpStream>,
    sent: u32,
    /// Updates not looked at yet.
    pub updates: VecDeque<Update>,
    pub bytes: u64,
    pub welcome: proto::Welcome,
    /// The other end has hung up, or is not there any more. After any other error it still is.
    pub gone: bool,
}
impl Caller {
    pub fn with(addr: &str, key: &str) -> Res<Caller> {
        let mut c = Caller::dial(addr)?;
        match c.ask(hello(key))? {
            Some(reply::What::Welcome(w)) => c.welcome = *w,
            r => return Err(format!("no welcome but {r:?}")),
        }
        Ok(c)
    }
    /// The code with which whoever has this key is turned away.
    pub fn turned_away(addr: &str, key: &str) -> Res<Code> {
        Caller::dial(addr)?.code(hello(key))
    }
    fn dial(addr: &str) -> Res<Caller> {
        let e = |e: std::io::Error| e.to_string();
        let mut out = dial(addr).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
        let from = BufReader::with_capacity(1 << 20, out.try_clone().map_err(e)?);
        out.write_all(MAGIC).map_err(e)?;
        Ok(Caller { out, from, sent: 0, updates: VecDeque::new(), bytes: 0, welcome: Default::default(), gone: false })
    }
    pub fn hang_up(&self) {
        // The other end may have done so already.
        let _ = self.out.shutdown(Shutdown::Both);
    }
    /// What to say of this error. The connection is gone with it, unless this is about a packet that stops
    /// halfway, or one that is too long. A system has many ways to say that somebody has hung up.
    fn failed(&mut self, e: std::io::Error) -> String {
        self.gone |= !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Other);
        e.to_string()
    }
    /// Sends a request and does not wait for its reply, which has this number.
    pub fn tell(&mut self, what: impl Into<What>) -> Res<u32> {
        self.sent += 1;
        let b = Request { id: self.sent, what: Some(what.into()), ..Default::default() }.encode_to_vec();
        self.out.write_all(&framed(&b)).map_err(|e| self.failed(e))?;
        Ok(self.sent)
    }
    /// The next packet, whatever it is. `None` if none begins to come in that time.
    pub fn packet(&mut self, until: Instant) -> Res<Option<packet::What>> {
        if self.from.buffer().is_empty() {
            let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            self.out.set_read_timeout(Some(left)).map_err(|e| self.failed(e))?;
            match std::io::BufRead::fill_buf(&mut self.from).map(|_| ()) {
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                r => r.map_err(|e| self.failed(e))?,
            }
            self.out.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| self.failed(e))?;
        }
        let Some(b) = read(&mut self.from, 1 << 30).map_err(|e| self.failed(e))? else {
            self.gone = true;
            return Err("the server closed the connection".into());
        };
        self.bytes += b.len() as u64 + 4;
        let p = Packet::decode_from_slice(&b).map_err(|e| format!("not a packet: {e}"))?;
        Ok(Some(p.what.ok_or("an empty packet")?))
    }
    pub fn ask(&mut self, what: impl Into<What>) -> Res<Option<reply::What>> {
        let r = self.reply(what, Duration::from_secs(60))?;
        if r.error.is_set() { Err(r.error.text.clone()) } else { Ok(r.what) }
    }
    /// Asks for something, and gives the code it is refused with.
    pub fn code(&mut self, what: impl Into<What>) -> Res<Code> {
        Ok(self.reply(what, Duration::from_secs(20))?.error.code.as_known().unwrap_or_default())
    }
    /// Asks for something and waits this long for the reply. The updates that come before it are kept.
    pub fn reply(&mut self, what: impl Into<What>, long: Duration) -> Res<proto::Reply> {
        let what = what.into();
        let name = format!("{what:?}").split('(').next().unwrap_or_default().to_string();
        let id = self.tell(what)?;
        let until = Instant::now() + long;
        while let Some(p) = self.packet(until)? {
            match p {
                packet::What::Reply(r) if r.id == id => return Ok(*r),
                packet::What::Reply(_) => {}
                packet::What::Update(u) => self.updates.push_back(*u),
            }
        }
        Err(format!("no reply to {name} within {long:?}"))
    }
}

/// A line of the log as text.
pub fn said(e: &proto::Event) -> String {
    e.words.iter().map(|w| w.text.as_str()).collect()
}
