use super::{DuplexStream, ErrorCode, KernelError, StreamTransport};
use prost::Message;
use protocol::{budget::stamp_deadline, frame, frame::Kind, pb};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex as StdMutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{self, AsyncWriteExt},
    sync::{Mutex, Semaphore, oneshot, watch},
    time::{Instant, timeout},
};

const VERSION: u32 = product::PROTOCOL_VERSION as u32;
const MAX_IN_FLIGHT: usize = 16;

pub struct FramedConnection {
    transport: Arc<dyn StreamTransport>,
    session: Mutex<Option<Arc<Session>>>,
    next_id: AtomicU64,
}

impl FramedConnection {
    pub fn new(transport: Arc<dyn StreamTransport>) -> Self {
        Self {
            transport,
            session: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    async fn connected(&self) -> Result<Arc<Session>, KernelError> {
        let mut current = self.session.lock().await;
        if let Some(session) = current.as_ref().filter(|session| !*session.closed.borrow()) {
            return Ok(session.clone());
        }
        let session = Session::open(self.transport.open().await?);
        *current = Some(session.clone());
        Ok(session)
    }

    pub async fn call(
        &self,
        request: pb::Request,
        budget: Duration,
    ) -> Result<pb::Response, KernelError> {
        self.call_scoped(request, budget, None)
            .await
            .map(|(reply, _)| reply)
    }

    pub(super) async fn close(&self) {
        if let Some(session) = self.session.lock().await.take() {
            session.closed.send_replace(true);
        }
    }

    pub(super) async fn call_scoped(
        &self,
        mut request: pb::Request,
        budget: Duration,
        owner: Option<&watch::Receiver<bool>>,
    ) -> Result<(pb::Response, watch::Receiver<bool>), KernelError> {
        let started = Instant::now();
        timeout(budget, async {
            let session = self.connected().await?;
            let mut closed = session.closed.subscribe();
            if owner.is_some_and(|owner| !owner.same_channel(&closed)) {
                return Err(KernelError {
                    code: ErrorCode::UnknownSubscription,
                    message: "subscription connection changed".into(),
                    retryable: true,
                });
            }
            request.id = self.next_id.fetch_add(1, Ordering::Relaxed);
            request.protocol_version = VERSION;
            let mut call = Call {
                session: &session,
                id: request.id,
                abort_on_drop: false,
            };
            let reply = tokio::select! {
                biased;
                result = call.run(request, started, budget) => result,
                _ = closed.wait_for(|value| *value) => Err(connection_closed()),
            }?;
            Ok((reply, closed))
        })
        .await
        .map_err(|_| timed_out())?
    }
}

type Stream = Box<dyn DuplexStream>;
type Pending = StdMutex<HashMap<u64, oneshot::Sender<pb::Response>>>;

struct Session {
    writer: Arc<Mutex<Option<io::WriteHalf<Stream>>>>,
    pending: Arc<Pending>,
    closed: watch::Sender<bool>,
    slots: Semaphore,
}

impl Session {
    fn open(stream: Stream) -> Arc<Self> {
        let (reader, writer) = io::split(stream);
        let writer = Arc::new(Mutex::new(Some(writer)));
        let pending = Arc::new(Pending::default());
        let (closed, mut shutdown) = watch::channel(false);
        let session = Arc::new(Self {
            writer: writer.clone(),
            pending: pending.clone(),
            closed: closed.clone(),
            slots: Semaphore::new(MAX_IN_FLIGHT),
        });
        tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = shutdown.changed() => (),
                _ = read_responses(reader, &pending) => { closed.send_replace(true); }
            }
            writer.lock().await.take();
        });
        session
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.closed.send_replace(true);
    }
}

async fn read_responses(mut reader: io::ReadHalf<Stream>, pending: &Pending) {
    while let Ok(payload) = frame::read_frame(&mut reader, Kind::Response).await {
        let Ok(response) = pb::Response::decode(payload.as_slice()) else {
            break;
        };
        if response.protocol_version != VERSION {
            break;
        }
        let sender = pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&response.id);
        if let Some(sender) = sender {
            let _ = sender.send(response);
        }
    }
}

struct Call<'session> {
    session: &'session Session,
    id: u64,
    abort_on_drop: bool,
}

impl Drop for Call<'_> {
    fn drop(&mut self) {
        if self.abort_on_drop {
            self.session.closed.send_replace(true);
        }
        self.session
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.id);
    }
}

impl Call<'_> {
    async fn run(
        &mut self,
        mut request: pb::Request,
        started: Instant,
        budget: Duration,
    ) -> Result<pb::Response, KernelError> {
        let _slot = self
            .session
            .slots
            .acquire()
            .await
            .map_err(|_| connection_closed())?;
        let (sender, receiver) = oneshot::channel();
        {
            let mut guard = self.session.writer.lock().await;
            if *self.session.closed.borrow() {
                return Err(connection_closed());
            }
            stamp_deadline(&mut request, budget.saturating_sub(started.elapsed()))
                .map_err(|_| timed_out())?;
            if request.encoded_len() > frame::MAX_REQUEST {
                return Err(invalid_request());
            }
            let bytes = frame::encode(Kind::Request, &request.encode_to_vec())
                .map_err(|_| invalid_request())?;
            if started.elapsed() >= budget {
                return Err(timed_out());
            }
            let mut writer = guard.take().ok_or_else(connection_closed)?;
            self.session
                .pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(self.id, sender);
            self.abort_on_drop = true;
            writer
                .write_all(&bytes)
                .await
                .map_err(|_| connection_closed())?;
            writer.flush().await.map_err(|_| connection_closed())?;
            *guard = Some(writer);
            self.abort_on_drop = false;
        }
        let response = receiver.await.map_err(|_| connection_closed())?;
        if let Some(pb::response::Result::Error(error)) = response.result {
            return Err(error.into());
        }
        Ok(response)
    }
}

fn invalid_request() -> KernelError {
    KernelError {
        code: ErrorCode::InvalidRequest,
        message: "request exceeds frame limit".into(),
        retryable: false,
    }
}

fn timed_out() -> KernelError {
    KernelError {
        code: ErrorCode::Timeout,
        message: "request timed out".into(),
        retryable: true,
    }
}

fn connection_closed() -> KernelError {
    KernelError {
        code: ErrorCode::ConnectionClosed,
        message: "control connection closed".into(),
        retryable: true,
    }
}

#[cfg(test)]
mod tests;
