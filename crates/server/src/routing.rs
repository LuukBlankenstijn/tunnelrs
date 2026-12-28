use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use arc_swap::ArcSwap;
use hyper::{body::Incoming, client::conn::http1::SendRequest};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use tunnelrs_proto::{Ack, ConnectorId, Hostname, TlsMode, read_ack, write_header};

pub type ForwardTable = ArcSwap<HashMap<Hostname, Arc<Pool>>>;

pub struct SessionHandle {
    pub id: u64,
    pub connector: ConnectorId,
    pub conn: Connection,
    pub idle_http: Mutex<HashMap<Hostname, Vec<SendRequest<Incoming>>>>,
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("opening data stream: {0}")]
    Stream(String),
    #[error("connector rejected data stream: {0:?}")]
    Rejected(Ack),
}

impl SessionHandle {
    pub fn new(id: u64, connector: ConnectorId, conn: Connection) -> Self {
        Self {
            id,
            connector,
            conn,
            idle_http: Mutex::new(HashMap::new()),
        }
    }

    pub async fn open_data_stream(
        &self,
        hostname: &str,
    ) -> Result<(SendStream, RecvStream), OpenError> {
        let (mut send, mut recv) = self
            .conn
            .open_bi()
            .await
            .map_err(|err| OpenError::Stream(err.to_string()))?;
        write_header(&mut send, hostname)
            .await
            .map_err(|err| OpenError::Stream(err.to_string()))?;
        match read_ack(&mut recv)
            .await
            .map_err(|err| OpenError::Stream(err.to_string()))?
        {
            Ack::Ok => Ok((send, recv)),
            rejected => Err(OpenError::Rejected(rejected)),
        }
    }
}

pub struct Pool {
    pub hostname: Hostname,
    pub tls: TlsMode,
    pub sessions: Vec<Arc<SessionHandle>>,
    next: AtomicUsize,
}

impl Pool {
    pub fn new(hostname: Hostname, tls: TlsMode, sessions: Vec<Arc<SessionHandle>>) -> Self {
        Self {
            hostname,
            tls,
            sessions,
            next: AtomicUsize::new(0),
        }
    }

    pub fn round_robin(&self) -> impl Iterator<Item = &Arc<SessionHandle>> {
        let start = match self.sessions.len() {
            0 => 0,
            len => self.next.fetch_add(1, Ordering::Relaxed) % len,
        };
        self.sessions[start..]
            .iter()
            .chain(self.sessions[..start].iter())
    }
}

pub enum Lookup {
    Live(Arc<Pool>),
    NoLiveConnector,
    Unknown,
}

pub fn lookup(table: &ForwardTable, hostname: &str, mode: TlsMode) -> Lookup {
    let hostname = hostname.trim_end_matches('.').to_ascii_lowercase();
    match find(&table.load(), &hostname) {
        Some(pool) if pool.tls != mode => Lookup::Unknown,
        Some(pool) if pool.sessions.is_empty() => Lookup::NoLiveConnector,
        Some(pool) => Lookup::Live(pool.clone()),
        None => Lookup::Unknown,
    }
}

fn find<'a>(routes: &'a HashMap<Hostname, Arc<Pool>>, hostname: &str) -> Option<&'a Arc<Pool>> {
    routes.get(hostname).or_else(|| {
        let (label, parent) = hostname.split_once('.')?;
        if label.is_empty() {
            return None;
        }
        routes.get(&format!("*.{parent}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes(entries: &[(&str, TlsMode)]) -> HashMap<Hostname, Arc<Pool>> {
        entries
            .iter()
            .map(|&(host, tls)| {
                let pool = Pool::new(host.to_owned(), tls, Vec::new());
                (host.to_owned(), Arc::new(pool))
            })
            .collect()
    }

    #[test]
    fn exact_route_wins_over_the_wildcard() {
        let routes = routes(&[
            ("*.example.com", TlsMode::Terminate),
            ("a.example.com", TlsMode::Terminate),
        ]);
        let matched = |host| find(&routes, host).map(|pool| pool.hostname.as_str());
        assert_eq!(matched("a.example.com"), Some("a.example.com"));
        assert_eq!(matched("b.example.com"), Some("*.example.com"));
    }

    #[test]
    fn wildcard_covers_exactly_one_label() {
        let routes = routes(&[("*.example.com", TlsMode::Terminate)]);
        for host in ["example.com", "a.b.example.com", ".example.com", "com"] {
            assert!(find(&routes, host).is_none(), "{host}");
        }
    }

    #[test]
    fn exact_route_of_the_other_mode_does_not_fall_back_to_the_wildcard() {
        let table = ForwardTable::from_pointee(routes(&[
            ("*.example.com", TlsMode::Terminate),
            ("a.example.com", TlsMode::Passthrough),
        ]));
        assert!(matches!(
            lookup(&table, "a.example.com", TlsMode::Terminate),
            Lookup::Unknown
        ));
        assert!(matches!(
            lookup(&table, "B.Example.com.", TlsMode::Terminate),
            Lookup::NoLiveConnector
        ));
    }
}
