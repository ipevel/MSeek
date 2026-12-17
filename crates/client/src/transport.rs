use super::KernelError;

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn unavailable(error: std::io::Error) -> KernelError {
    KernelError {
        code: super::ErrorCode::ServiceUnavailable,
        message: error.kind().to_string(),
        retryable: true,
    }
}

pub trait DuplexStream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> DuplexStream for T {}
#[async_trait::async_trait]
pub trait StreamTransport: Send + Sync {
    async fn open(&self) -> Result<Box<dyn DuplexStream>, KernelError>;
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub struct UnixSocket(pub std::path::PathBuf);
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[async_trait::async_trait]
impl StreamTransport for UnixSocket {
    async fn open(&self) -> Result<Box<dyn DuplexStream>, KernelError> {
        let stream = tokio::net::UnixStream::connect(&self.0)
            .await
            .map_err(unavailable)?;
        Ok(Box::new(stream))
    }
}
#[cfg(windows)]
pub struct NamedPipe(pub String);
#[cfg(windows)]
#[async_trait::async_trait]
impl StreamTransport for NamedPipe {
    async fn open(&self) -> Result<Box<dyn DuplexStream>, KernelError> {
        use tokio::net::windows::named_pipe::ClientOptions;
        open_pipe(|| ClientOptions::new().open(&self.0))
            .await
            .map(|pipe| Box::new(pipe) as Box<dyn DuplexStream>)
    }
}

#[cfg(windows)]
async fn open_pipe<Stream>(
    mut connect: impl FnMut() -> std::io::Result<Stream>,
) -> Result<Stream, KernelError> {
    const ERROR_PIPE_BUSY: i32 = 231;
    for _ in 1..20 {
        match connect() {
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            result => return result.map_err(unavailable),
        }
    }
    connect().map_err(unavailable)
}

#[cfg(all(test, windows))]
#[tokio::test(start_paused = true)]
async fn named_pipe_retries_only_busy_errors() {
    use std::{io::Error, time::Duration};
    for (code, attempts) in [(231, 20), (5, 1)] {
        let mut count = 0;
        let start = tokio::time::Instant::now();
        let error = open_pipe(|| {
            count += 1;
            Err::<(), _>(Error::from_raw_os_error(code))
        })
        .await
        .unwrap_err();
        assert_eq!(error.code, super::ErrorCode::ServiceUnavailable);
        assert!(error.retryable);
        assert_eq!(count, attempts);
        assert_eq!(start.elapsed(), Duration::from_millis((attempts - 1) * 50));
    }
}
