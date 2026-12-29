//! Packets over WebSocket: one text or binary frame each. The connection is plain `ws://`.

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, accept_async_with_config, connect_async_with_config,
};

use super::packing::Packet;
use super::wire::Ended;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(super) struct Sender(SplitSink<Socket, Frame>);
pub(super) struct Receiver(SplitStream<Socket>);

pub(super) async fn connect(
    address: &str,
    max_packet: usize,
) -> Result<(Sender, Receiver), String> {
    let url = format!("ws://{address}/");
    let connecting = connect_async_with_config(url, Some(limits(max_packet)), true);
    let (socket, _) = connecting.await.map_err(|error| error.to_string())?;
    Ok(halves(socket))
}

pub(super) async fn accept(
    stream: TcpStream,
    max_packet: usize,
) -> Result<(Sender, Receiver), String> {
    // Without this, small packets wait for more data. It is only slower when it fails.
    let _ = stream.set_nodelay(true);
    let stream = MaybeTlsStream::Plain(stream);
    let accepting = accept_async_with_config(stream, Some(limits(max_packet)));
    accepting.await.map(halves).map_err(|error| error.to_string())
}

fn limits(max_packet: usize) -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(max_packet)).max_frame_size(Some(max_packet))
}

fn halves(socket: Socket) -> (Sender, Receiver) {
    let (sink, stream) = socket.split();
    (Sender(sink), Receiver(stream))
}

impl Sender {
    pub async fn send(&mut self, packet: Packet) -> Result<(), ()> {
        let frame = match packet {
            Packet::Text(text) => Frame::Text(text),
            Packet::Binary(bytes) => Frame::Binary(bytes),
        };
        self.0.send(frame).await.map_err(|_| ())
    }

    pub async fn say_goodbye(mut self, reason: &'static str) {
        let frame = CloseFrame { code: CloseCode::Policy, reason: reason.into() };
        // The client may be gone already, so it doesn't matter whether this works.
        let _ = self.0.send(Frame::Close(Some(frame))).await;
    }

    pub async fn leave(mut self) {
        // The program doesn't listen any more, so it doesn't matter whether this works.
        let _ = self.0.close().await;
    }
}

impl Receiver {
    pub async fn next(&mut self) -> Result<Packet, Ended> {
        loop {
            return match self.0.next().await {
                Some(Ok(Frame::Text(text))) => Ok(Packet::Text(text)),
                Some(Ok(Frame::Binary(bytes))) => Ok(Packet::Binary(bytes)),
                Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => continue,
                Some(Ok(Frame::Close(Some(frame)))) => Err(Ended::Closed(frame.reason.to_string())),
                Some(Ok(Frame::Close(None))) | None => Err(Ended::Closed(String::new())),
                Some(Ok(_)) => Err(Ended::Failed("a frame was no packet".into())),
                Some(Err(error)) => Err(Ended::Failed(error.to_string())),
            };
        }
    }
}
