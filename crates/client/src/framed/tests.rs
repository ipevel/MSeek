use super::*;
use pb::{request::Method, response::Result as Reply};
use tokio::{
    io::{AsyncReadExt, DuplexStream},
    sync::mpsc,
    task::JoinHandle,
    time::advance,
};

const LONG: Duration = Duration::from_secs(10);
const SHORT: Duration = Duration::from_millis(500);

struct FakeTransport(Mutex<mpsc::UnboundedReceiver<DuplexStream>>);

#[async_trait::async_trait]
impl StreamTransport for FakeTransport {
    async fn open(&self) -> Result<Stream, KernelError> {
        let stream = self
            .0
            .lock()
            .await
            .recv()
            .await
            .ok_or_else(connection_closed)?;
        Ok(Box::new(stream))
    }
}

fn setup() -> (Arc<FramedConnection>, mpsc::UnboundedSender<DuplexStream>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let transport = FakeTransport(Mutex::new(receiver));
    (Arc::new(FramedConnection::new(Arc::new(transport))), sender)
}

fn stream(sender: &mpsc::UnboundedSender<DuplexStream>, capacity: usize) -> DuplexStream {
    let (client, server) = io::duplex(capacity);
    sender.send(client).unwrap();
    server
}

fn request(delay: u32) -> pb::Request {
    pb::Request {
        method: Some(Method::TestDelay(pb::TestDelayRequest {
            timeout_ms: delay,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn call(
    client: &Arc<FramedConnection>,
    delay: u32,
    budget: Duration,
) -> JoinHandle<Result<pb::Response, KernelError>> {
    let client = client.clone();
    tokio::spawn(async move { client.call(request(delay), budget).await })
}

async fn receive(server: &mut DuplexStream) -> pb::Request {
    let payload = frame::read_frame(server, Kind::Request).await.unwrap();
    let request = pb::Request::decode(payload.as_slice()).unwrap();
    assert_eq!(request.protocol_version, VERSION);
    assert_ne!(request.id, 0);
    request
}

async fn reply(server: &mut DuplexStream, id: u64, result: Reply) {
    let response = pb::Response {
        id,
        protocol_version: VERSION,
        result: Some(result),
    };
    let bytes = frame::encode(Kind::Response, &response.encode_to_vec()).unwrap();
    server.write_all(&bytes).await.unwrap();
}

fn delay_reply(delay_ms: u32) -> Reply {
    Reply::TestDelay(pb::TestDelayResponse { delay_ms })
}

#[tokio::test(start_paused = true)]
async fn timeout_includes_the_send_lock_and_drain() {
    for waiting_for_lock in [false, true] {
        let (client, sender) = setup();
        let mut server = stream(&sender, 1);
        let session = client.connected().await.unwrap();
        let lock = if waiting_for_lock {
            Some(session.writer.lock().await)
        } else {
            None
        };
        let error = client.call(request(1), SHORT).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Timeout);
        assert_eq!(*session.closed.borrow(), !waiting_for_lock);
        assert!(session.pending.lock().unwrap().is_empty());
        drop(lock);
        if waiting_for_lock {
            let next = call(&client, 2, LONG);
            let request = receive(&mut server).await;
            reply(&mut server, request.id, delay_reply(2)).await;
            assert_eq!(next.await.unwrap().unwrap().result, Some(delay_reply(2)));
        } else {
            let mut bytes = Vec::new();
            server.read_to_end(&mut bytes).await.unwrap();
            assert!(!bytes.is_empty());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn timeout_includes_opening_the_control_connection() {
    let (client, _sender) = setup();
    let error = client.call(request(1), SHORT).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::Timeout);
    assert!(error.retryable);
    assert!(client.session.try_lock().unwrap().is_none());
}

#[tokio::test(start_paused = true)]
async fn wire_budget_deducts_time_spent_waiting_to_send() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    let session = client.connected().await.unwrap();
    let lock = session.writer.lock().await;
    let before = std::time::SystemTime::now();
    let (response, ()) = tokio::join!(biased; client.call(request(1), SHORT), async {
        advance(Duration::from_millis(100)).await;
        drop(lock);
        let sent = receive(&mut server).await;
        assert_eq!(sent.timeout_ms, 320);
        let deadline = std::time::UNIX_EPOCH + Duration::from_millis(sent.deadline_unix_ms as u64);
        assert!(deadline > before && deadline <= std::time::SystemTime::now() + Duration::from_millis(320));
        reply(&mut server, sent.id, delay_reply(1)).await;
    });
    response.unwrap();
}

#[tokio::test(start_paused = true)]
async fn error_result_raises_host_error() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    for (code, expected) in [
        ("not_implemented", ErrorCode::NotImplemented),
        ("new_code", ErrorCode::Other("new_code".into())),
    ] {
        let task = call(&client, 1, LONG);
        let sent = receive(&mut server).await;
        reply(
            &mut server,
            sent.id,
            Reply::Error(pb::Error {
                code: code.into(),
                message: "later".into(),
                retryable: false,
            }),
        )
        .await;
        let error = task.await.unwrap().unwrap_err();
        assert_eq!(error.code, expected);
        assert_eq!(error.message, "later");
        assert!(!error.retryable);
    }
}

#[tokio::test(start_paused = true)]
async fn out_of_order_responses_match_their_requests() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    let tasks = [60, 10, 30].map(|delay| call(&client, delay, LONG));
    let mut requests = Vec::new();
    for _ in 0..3 {
        let sent = receive(&mut server).await;
        let Some(Method::TestDelay(test)) = sent.method else {
            panic!()
        };
        requests.push((test.timeout_ms, sent.id));
    }
    requests.sort_unstable();
    for (delay, id) in requests {
        reply(&mut server, id, delay_reply(delay)).await;
    }
    for (task, expected) in tasks.into_iter().zip([60, 10, 30]) {
        assert_eq!(
            task.await.unwrap().unwrap().result,
            Some(delay_reply(expected))
        );
    }
}

#[tokio::test(start_paused = true)]
async fn dropped_connection_fails_pending_calls() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    let tasks = [1, 2].map(|delay| call(&client, delay, LONG));
    receive(&mut server).await;
    receive(&mut server).await;
    drop(server);
    for task in tasks {
        let error = task.await.unwrap().unwrap_err();
        assert_eq!(error.code, ErrorCode::ConnectionClosed);
        assert!(error.retryable);
    }
    let mut next = stream(&sender, 1024);
    let task = call(&client, 3, LONG);
    let sent = receive(&mut next).await;
    reply(&mut next, sent.id, delay_reply(3)).await;
    task.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_connection_the_service_dropped_is_closed() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    let task = call(&client, 1, LONG);
    receive(&mut server).await;
    server.shutdown().await.unwrap();
    assert_eq!(
        task.await.unwrap().unwrap_err().code,
        ErrorCode::ConnectionClosed
    );
    assert_eq!(server.read(&mut [0]).await.unwrap(), 0);
    assert!(
        *client
            .session
            .lock()
            .await
            .as_ref()
            .unwrap()
            .closed
            .borrow()
    );
}

#[tokio::test(start_paused = true)]
async fn cancelling_a_sent_request_keeps_the_connection() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    let task = call(&client, 1, LONG);
    let first = receive(&mut server).await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    let next = call(&client, 2, LONG);
    let second = receive(&mut server).await;
    reply(&mut server, first.id, delay_reply(1)).await;
    reply(&mut server, second.id, delay_reply(2)).await;
    assert_eq!(next.await.unwrap().unwrap().result, Some(delay_reply(2)));
    assert!(
        client
            .connected()
            .await
            .unwrap()
            .pending
            .lock()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_request_keeps_the_shared_connection() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1024);
    for method in [request(1).method, Some(Method::Claim(Default::default()))] {
        let status = call(&client, 2, LONG);
        let sent = receive(&mut server).await;
        let unanswered = pb::Request {
            method,
            ..Default::default()
        };
        let error = client.call(unanswered, SHORT).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Timeout);
        receive(&mut server).await;
        reply(&mut server, sent.id, delay_reply(2)).await;
        status.await.unwrap().unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn seventeenth_request_waits_for_a_reply() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 4096);
    let mut tasks = Vec::new();
    let mut ids = Vec::new();
    for delay in 1..=16 {
        tasks.push(call(&client, delay, LONG));
        ids.push(receive(&mut server).await.id);
    }
    let (last, ()) = tokio::join!(biased; client.call(request(17), LONG), async {
        tokio::select! {
            biased;
            _ = server.read_u8() => panic!("request exceeded the in-flight limit"),
            _ = std::future::ready(()) => (),
        }
        for id in ids {
            reply(&mut server, id, delay_reply(1)).await;
        }
        let sent = receive(&mut server).await;
        reply(&mut server, sent.id, delay_reply(17)).await;
    });
    assert_eq!(last.unwrap().result, Some(delay_reply(17)));
    for task in tasks {
        task.await.unwrap().unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn cancelling_a_partial_frame_aborts_the_stream() {
    let (client, sender) = setup();
    let mut server = stream(&sender, 1);
    let task = call(&client, 1, LONG);
    server.read_exact(&mut [0]).await.unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    let mut rest = Vec::new();
    server.read_to_end(&mut rest).await.unwrap();
    assert!(rest.len() < frame::HEADER_SIZE);
}

#[tokio::test(start_paused = true)]
async fn malformed_or_incompatible_replies_close_the_stream() {
    let (client, sender) = setup();
    let incompatible = pb::Response {
        protocol_version: VERSION + 1,
        ..Default::default()
    };
    for bytes in [
        vec![0; frame::HEADER_SIZE],
        frame::encode(Kind::Response, &[255]).unwrap(),
        frame::encode(Kind::Response, &incompatible.encode_to_vec()).unwrap(),
    ] {
        let mut server = stream(&sender, 1024);
        let task = call(&client, 1, LONG);
        receive(&mut server).await;
        server.write_all(&bytes).await.unwrap();
        assert_eq!(
            task.await.unwrap().unwrap_err().code,
            ErrorCode::ConnectionClosed
        );
    }
}
