//! The other end of the engine's own protocol: a connection, for tests and tools.
use crate::desk::framed;
use crate::door::{read, MAGIC, VERSION};
use crate::proto::{self, packet, reply, request::What, Packet, Request, Update};
use crate::wire::dial;
use buffa::Message;
use std::collections::VecDeque;
use std::io::{BufReader, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

pub struct Caller {
    out: TcpStream,
    from: BufReader<TcpStream>,
    sent: u32,
    /// Updates not looked at yet.
    pub updates: VecDeque<Update>,
    pub bytes: u64,
    pub welcome: proto::Welcome,
}
impl Caller {
    pub fn with(addr: &str, key: &str) -> Res<Caller> {
        let e = |e: std::io::Error| e.to_string();
        let mut out = dial(addr).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
        let from = BufReader::with_capacity(1 << 20, out.try_clone().map_err(e)?);
        out.write_all(MAGIC).map_err(e)?;
        let mut c = Caller { out, from, sent: 0, updates: VecDeque::new(), bytes: 0, welcome: Default::default() };
        let hello = proto::Hello { version: VERSION, key: key.into(), client: "convoke-engine".into(), ..Default::default() };
        match c.ask(hello)? {
            Some(reply::What::Welcome(w)) => c.welcome = *w,
            r => return Err(format!("no welcome but {r:?}")),
        }
        Ok(c)
    }
    pub fn hang_up(&self) {
        // The other end may have done so already.
        let _ = self.out.shutdown(Shutdown::Both);
    }
    /// Sends a request and does not wait for its reply, which has this number.
    pub fn tell(&mut self, what: impl Into<What>) -> Res<u32> {
        self.sent += 1;
        let b = Request { id: self.sent, what: Some(what.into()), ..Default::default() }.encode_to_vec();
        self.out.write_all(&framed(&b)).map_err(|e| e.to_string())?;
        Ok(self.sent)
    }
    /// The next packet, whatever it is. `None` if none begins to come in that time.
    pub fn packet(&mut self, until: Instant) -> Res<Option<packet::What>> {
        if self.from.buffer().is_empty() {
            let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            self.out.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
            match std::io::BufRead::fill_buf(&mut self.from) {
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
                r => drop(r.map_err(|e| e.to_string())?),
            }
            self.out.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
        }
        let b = read(&mut self.from, 1 << 30).map_err(|e| e.to_string())?.ok_or("the server closed the connection")?;
        self.bytes += b.len() as u64 + 4;
        let p = Packet::decode_from_slice(&b).map_err(|e| format!("not a packet: {e}"))?;
        Ok(Some(p.what.ok_or("an empty packet")?))
    }
    pub fn ask(&mut self, what: impl Into<What>) -> Res<Option<reply::What>> {
        let r = self.reply(what, Duration::from_secs(60))?;
        if r.error.is_set() { Err(r.error.text.clone()) } else { Ok(r.what) }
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
