//! What a wrong setting for the encryption looks like.

use std::net::TcpListener;
use std::thread;

use super::*;

#[test]
fn a_port_for_another_kind_of_encryption_says_which_one_to_try() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let host = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.write_all(b"* OK ready\r\n").unwrap();
        // Until the other side has read it and left.
        let _ = stream.read_to_end(&mut Vec::new());
    });
    let server = MailServer { host: "127.0.0.1".into(), port, security: MailSecurity::Tls };
    let Err(Trouble::Offline(text)) = Line::open(&server, &Arc::default()) else {
        panic!("it has no encryption there")
    };
    assert!(text.contains("STARTTLS"), "{text}");
    host.join().unwrap();
}
