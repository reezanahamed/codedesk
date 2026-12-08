//! The network connection to a server.

use std::future::Future;
use std::io;
use std::net::SocketAddr;

use core_common::limits::SSH_NEXT_ADDRESS_DELAY;
use tokio::net::{TcpStream, lookup_host};
use tokio::task::JoinSet;
use tokio::time::sleep;

/// Connects to the first address of `host` that answers.
pub(crate) async fn connect(host: &str, port: u16) -> io::Result<TcpStream> {
    let addresses = lookup_host((host, port)).await?.collect();
    first_answer(addresses, TcpStream::connect).await
}

/// Tries the addresses a short time after each other without giving up the earlier
/// ones: broken IPv6 must not hide a working IPv4 address.
async fn first_answer<T, F>(
    addresses: Vec<SocketAddr>,
    connect: impl Fn(SocketAddr) -> F,
) -> io::Result<T>
where
    T: Send + 'static,
    F: Future<Output = io::Result<T>> + Send + 'static,
{
    let mut waiting = addresses.into_iter();
    let mut tries = JoinSet::new();
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address found");
    loop {
        let next = waiting.next();
        let more = next.is_some();
        if let Some(address) = next {
            tries.spawn(connect(address));
        }
        tokio::select! {
            answer = tries.join_next() => match answer {
                // The other tries end when `tries` is dropped.
                Some(Ok(Ok(stream))) => return Ok(stream),
                Some(Ok(Err(error))) => last = error,
                Some(Err(error)) => last = io::Error::other(error),
                None => return Err(last),
            },
            () = sleep(SSH_NEXT_ADDRESS_DELAY), if more => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses() -> Vec<SocketAddr> {
        vec![
            "[2001:db8::1]:22".parse().unwrap(),
            "203.0.113.10:22".parse().unwrap(),
        ]
    }

    #[tokio::test]
    async fn a_silent_address_does_not_block_the_next_one() {
        let found = first_answer(addresses(), |address| async move {
            if address.is_ipv6() {
                std::future::pending::<()>().await;
            }
            Ok(address)
        });
        let found = tokio::time::timeout(SSH_NEXT_ADDRESS_DELAY * 8, found).await;
        assert!(found.unwrap().unwrap().is_ipv4());
    }

    #[tokio::test]
    async fn a_slow_first_address_can_still_win() {
        let found = first_answer(addresses(), |address| async move {
            if address.is_ipv6() {
                sleep(SSH_NEXT_ADDRESS_DELAY * 2).await;
                return Ok(address);
            }
            Err(io::Error::other("refused"))
        });
        assert!(found.await.unwrap().is_ipv6());
    }

    #[tokio::test]
    async fn all_refused_or_no_address_is_an_error() {
        let refuse = |_| async { Err::<(), _>(io::Error::other("refused")) };
        let error = first_answer(addresses(), refuse).await.unwrap_err();
        assert_eq!(error.to_string(), "refused");
        assert!(first_answer(Vec::new(), refuse).await.is_err());
    }
}
