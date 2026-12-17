use protocol::frame::{self, FrameError, HEADER_SIZE, Kind, MAX_REQUEST, MAX_RESPONSE};

fn header(kind: Kind) -> [u8; HEADER_SIZE] {
    frame::encode(kind, b"x").unwrap()[..HEADER_SIZE]
        .try_into()
        .unwrap()
}

#[cfg(feature = "tokio")]
fn read(reader: &mut &[u8], kind: Kind) -> Result<Vec<u8>, FrameError> {
    use std::task::{Context, Poll, Waker};
    let mut future = std::pin::pin!(frame::read_frame(reader, kind));
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("slice reader must complete synchronously"),
    }
}

#[test]
fn round_trip() {
    let packet = frame::encode(Kind::Request, b"payload").unwrap();
    assert_eq!(packet, b"MSK\x00\x01\0\x01\0\x07\0\0\0payload");
    #[cfg(feature = "tokio")]
    {
        let pair = packet.repeat(2);
        let mut reader = pair.as_slice();
        assert_eq!(read(&mut reader, Kind::Request).unwrap(), b"payload");
        assert_eq!(reader, packet);
    }
}

#[test]
fn rejects_bad_headers() {
    for (offset, bytes, code) in [
        (0, &b"XDCP"[..], "bad_magic"),
        (4, &[2, 0], "unsupported_version"),
        (6, &[2, 0], "unexpected_kind"),
        (8, &[0; 4], "invalid_length"),
    ] {
        let mut bad = header(Kind::Request);
        bad[offset..offset + bytes.len()].copy_from_slice(bytes);
        assert_eq!(
            frame::parse_header(&bad, Kind::Request).unwrap_err().code(),
            code
        );
    }
    assert!(matches!(
        frame::encode(Kind::Request, &[]),
        Err(FrameError::InvalidLength(0))
    ));
}

#[test]
fn rejects_oversized_lengths() {
    for (kind, limit) in [(Kind::Response, MAX_RESPONSE), (Kind::Request, MAX_REQUEST)] {
        let mut bytes = header(kind);
        bytes[8..].copy_from_slice(&(limit as u32).to_le_bytes());
        assert_eq!(frame::parse_header(&bytes, kind).unwrap(), limit);
        bytes[8..].copy_from_slice(&(limit as u32 + 1).to_le_bytes());
        assert!(
            matches!(frame::parse_header(&bytes, kind), Err(FrameError::InvalidLength(size)) if size == limit + 1)
        );
        assert!(
            matches!(frame::encode(kind, &vec![0; limit + 1]), Err(FrameError::InvalidLength(size)) if size == limit + 1)
        );
    }
}

#[cfg(feature = "tokio")]
#[test]
fn checks_header_before_allocation() {
    let mut packet = frame::encode(Kind::Response, b"untouched").unwrap();
    packet[8..HEADER_SIZE].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut reader = packet.as_slice();
    assert!(
        matches!(read(&mut reader, Kind::Response), Err(FrameError::InvalidLength(size)) if size == u32::MAX as usize)
    );
    assert_eq!(reader, b"untouched");
}

#[cfg(feature = "tokio")]
#[test]
fn truncated_header_and_payload_are_io_errors() {
    let packet = frame::encode(Kind::Response, b"abc").unwrap();
    for length in [HEADER_SIZE - 1, packet.len() - 1] {
        assert!(
            matches!(read(&mut &packet[..length], Kind::Response), Err(FrameError::Io(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof)
        );
    }
}
