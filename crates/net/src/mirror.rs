use super::{HttpClient, Method, Policy, Request, Response, Url};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Sources {
    client: HttpClient,
    policy: Policy,
    first: AtomicUsize,
}

impl Sources {
    pub fn new(client: HttpClient, policy: Policy) -> Self {
        Self {
            client,
            policy,
            first: AtomicUsize::new(0),
        }
    }

    pub async fn first_answer<T>(
        &self,
        urls: &[Url],
        f: impl AsyncFn(Response) -> Option<T>,
    ) -> Option<T> {
        let first = self.first.load(Ordering::Relaxed);
        for step in 0..urls.len() {
            let index = (first + step) % urls.len();
            let req = Request::new(Method::GET, urls[index].clone());
            if let Ok(reply) = self.client.send(req, &self.policy).await
                && reply.status == 200
                && !reply.truncated
                && let Some(answer) = f(reply).await
            {
                self.first.store(index, Ordering::Relaxed);
                return Some(answer);
            }
        }
        None
    }
}
