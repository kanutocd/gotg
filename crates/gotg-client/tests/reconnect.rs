//! Native client behaviour when the server closes a room socket for good.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gotg_client::NetworkConnection;
use gotg_core::Player;
use tokio_tungstenite::tungstenite::{accept, protocol::CloseFrame, Message};

/// Serves one room creation, then closes every socket with `code`.
fn fake_server(code: u16) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let sockets = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&sockets);
    std::thread::spawn(move || {
        let (mut http, _) = listener.accept().unwrap();
        let mut buffer = [0; 2048];
        let _ = http.read(&mut buffer).unwrap();
        let body = format!(
            r#"{{"version":{},"room_code":"ABCDEF","player":"White","reconnect_token":"t"}}"#,
            gotg_protocol::PROTOCOL_VERSION
        );
        write!(
            http,
            "HTTP/1.1 201 Created\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        drop(http);
        for stream in listener.incoming() {
            let mut socket = accept(stream.unwrap()).unwrap();
            counter.fetch_add(1, Ordering::SeqCst);
            let error = gotg_protocol::ServerMessage::new(gotg_protocol::ServerEvent::Error {
                message: "rejected".into(),
            });
            let _ = socket.send(Message::Text(serde_json::to_string(&error).unwrap()));
            let _ = socket.close(Some(CloseFrame {
                code: code.into(),
                reason: "".into(),
            }));
            while socket.read().is_ok() {}
        }
    });
    (format!("http://{address}"), sockets)
}

fn sockets_opened_after_close(code: u16) -> usize {
    let (url, sockets) = fake_server(code);
    let _connection = NetworkConnection::open(&url, None, Player::White).unwrap();
    std::thread::sleep(Duration::from_millis(2500));
    sockets.load(Ordering::SeqCst)
}

#[test]
fn stops_retrying_when_the_token_is_rejected() {
    assert_eq!(sockets_opened_after_close(4001), 1);
}

#[test]
fn stops_retrying_when_the_seat_is_taken_over() {
    assert_eq!(sockets_opened_after_close(4002), 1);
}
