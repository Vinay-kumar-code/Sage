//! A loopback-only scripted HTTP peer for integration tests. No external services or keys.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct Step {
    pub route: &'static str,
    pub status: u16,
    pub headers: &'static str,
    pub body: &'static str,
}

pub fn peer(steps: Vec<Step>) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for step in steps {
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
            let mut reader = BufReader::new(&sock);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut headers).unwrap() > 0);
            }
            assert!(
                headers.starts_with(step.route),
                "Expected {}, got {:?}",
                step.route,
                headers.lines().next()
            );
            let len = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length: ")
                        .map(|n| n.parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            let mut body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            requests.push(headers.to_lowercase() + &String::from_utf8(body).unwrap());
            write!(
                sock,
                "HTTP/1.1 {} Test\r\nConnection: close\r\nContent-Length: {}\r\n{}\r\n{}",
                step.status,
                step.body.len(),
                step.headers,
                step.body
            )
            .unwrap();
        }
        requests
    });
    (url, server)
}
