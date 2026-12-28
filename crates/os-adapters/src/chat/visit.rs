//! One connection, from the first line to the last one.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use os_core::{ChatNews, ChatOrder, HearChat, IrcLine, Network, tr, tr_with};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_rustls::rustls::ClientConfig;

use super::queue::Queue;
use super::register::{Registration, Step};
use super::wire::{self, Receiver, Sender};

/// How long the server may take to let somebody in, and then its service to know who it is.
const TO_REGISTER: Duration = Duration::from_secs(60);
const TO_CONFIRM: Duration = Duration::from_secs(5);
/// After so long without a line, the server is asked whether it is still there.
const QUIET: Duration = Duration::from_secs(120);
const TO_ANSWER: Duration = Duration::from_secs(60);
/// How long to look for the reason when the connection broke.
const TO_LEAVE: Duration = Duration::from_secs(1);
/// Lines that come so close together are one piece of news, so that a crowded channel is not drawn
/// for each of them.
const TOGETHER: Duration = Duration::from_millis(40);
const MAX_TOGETHER: usize = 500;
/// Shorter passwords could be a part of any word.
const MIN_HIDDEN: usize = 4;

pub struct Visit<'a> {
    pub network: &'a Network,
    pub password: Option<&'a str>,
    pub hear: &'a HearChat,
}

pub enum Ended {
    Left,
    /// It would only happen again.
    Refused(String),
    Broke(String),
}

/// What is known about the connection while it is there.
struct State<'a> {
    registration: Registration<'a>,
    is_in: bool,
    /// The registration has to be over by then.
    until: Instant,
    queue: Queue,
    /// Lines that the engine has not heard yet, and when it will.
    news: Vec<String>,
    news_due: Option<Instant>,
    /// When the server said something last, and whether it was asked since then.
    heard: Instant,
    is_asked: bool,
    /// The last words of the server, such as why it throws the person out.
    farewell: Option<String>,
}

impl Visit<'_> {
    pub async fn go(
        &self,
        tls: fn() -> Result<ClientConfig, String>,
        orders: &mut UnboundedReceiver<ChatOrder>,
    ) -> Ended {
        let connecting = wire::connect(self.network, tls);
        tokio::pin!(connecting);
        let connected = loop {
            tokio::select! {
                connected = &mut connecting => break connected,
                order = orders.recv() => {
                    if !matches!(order, Some(ChatOrder::Line(_))) {
                        return Ended::Left;
                    }
                }
            }
        };
        match connected {
            Ok((receiver, sender)) => self.talk(receiver, sender, orders).await,
            Err(reason) => Ended::Broke(reason),
        }
    }

    async fn talk(
        &self,
        mut receiver: Receiver,
        mut sender: Sender,
        orders: &mut UnboundedReceiver<ChatOrder>,
    ) -> Ended {
        let now = Instant::now();
        let mut state = State {
            registration: Registration::new(self.network, self.password),
            is_in: false,
            until: now + TO_REGISTER,
            queue: Queue::new(now),
            news: Vec::new(),
            news_due: None,
            heard: now,
            is_asked: false,
            farewell: None,
        };
        // `exchange` never returns `Ok`: it goes on until the connection ends.
        let Err(mut ended) = self.exchange(&mut state, &mut receiver, &mut sender, orders).await;
        if matches!(ended, Ended::Broke(_)) && state.farewell.is_none() {
            ended = self.last_words(&mut state, &mut receiver, &mut sender).await.unwrap_or(ended);
        }
        if state.is_in {
            self.tell(&mut state);
        }
        sender.close().await;
        match (ended, state.farewell) {
            (Ended::Broke(_), Some(words)) => Ended::Broke(words),
            (ended, _) => ended,
        }
    }

    /// Servers that throw somebody out hang up at once. Then sending fails first, although the reason
    /// has already come.
    async fn last_words(
        &self,
        state: &mut State<'_>,
        receiver: &mut Receiver,
        sender: &mut Sender,
    ) -> Option<Ended> {
        while let Ok(Ok(lines)) = timeout(TO_LEAVE, receiver.next()).await {
            for line in lines {
                if let Err(ended @ Ended::Refused(_)) = self.take(state, line, sender).await {
                    return Some(ended);
                }
            }
            if state.farewell.is_some() {
                break;
            }
        }
        None
    }

    /// Speaks with the server until the connection ends. Its type of success, `Infallible`, has no values, so the
    /// result is always `Err`.
    async fn exchange(
        &self,
        state: &mut State<'_>,
        receiver: &mut Receiver,
        sender: &mut Sender,
        orders: &mut UnboundedReceiver<ChatOrder>,
    ) -> Result<std::convert::Infallible, Ended> {
        for line in state.registration.begin() {
            sender.send(&line).await.map_err(Ended::Broke)?;
        }
        loop {
            tokio::select! {
                lines = receiver.next() => {
                    (state.heard, state.is_asked) = (Instant::now(), false);
                    for line in lines.map_err(Ended::Broke)? {
                        self.take(state, line, sender).await?;
                    }
                }
                order = orders.recv() => match order {
                    Some(ChatOrder::Line(line)) if state.is_in => state.queue.push(line),
                    Some(ChatOrder::Line(_)) => {}
                    Some(ChatOrder::Leave(words)) => {
                        // It may be gone already, so it doesn't matter whether this works.
                        let _ = sender.send(&format!("QUIT :{words}")).await;
                        return Err(Ended::Left);
                    }
                    None => return Err(Ended::Left),
                },
                () = sleep_until(state.next_due()) => {}
            }
            self.do_what_is_due(state, sender).await?;
        }
    }

    async fn take(
        &self,
        state: &mut State<'_>,
        line: String,
        sender: &mut Sender,
    ) -> Result<(), Ended> {
        let Some(read) = IrcLine::parse(&line) else { return Ok(()) };
        match read.command.as_str() {
            "PING" => {
                let answer = format!("PONG :{}", read.last());
                return sender.send(&answer).await.map_err(Ended::Broke);
            }
            "PONG" | "AUTHENTICATE" => {}
            "ERROR" => state.farewell = Some(self.hidden(read.last())),
            // Banned. Coming back again and again would only make it worse.
            "465" => {
                return Err(Ended::Refused(tr_with(
                    "{network} does not let you in: {reason}",
                    &[("network", &self.network.name), ("reason", &self.hidden(read.last()))],
                )));
            }
            _ => state.keep(self.hidden(&line)),
        }
        if state.is_in {
            return Ok(());
        }
        let was_welcome = state.registration.is_welcome;
        match state.registration.hear(&read) {
            Step::Send(lines) => {
                for line in lines {
                    sender.send(&line).await.map_err(Ended::Broke)?;
                }
            }
            Step::Done => self.enter(state),
            Step::Refused(reason) => return Err(Ended::Refused(reason)),
            Step::Wait => {}
        }
        if state.registration.is_welcome && !was_welcome {
            state.until = Instant::now() + TO_CONFIRM;
        }
        Ok(())
    }

    fn enter(&self, state: &mut State) {
        state.is_in = true;
        let Registration { nick, abilities, .. } = &state.registration;
        (self.hear)(ChatNews::Ready { nick: nick.clone(), abilities: abilities.clone() });
    }

    async fn do_what_is_due(
        &self,
        state: &mut State<'_>,
        sender: &mut Sender,
    ) -> Result<(), Ended> {
        let now = Instant::now();
        if !state.is_in && now >= state.until {
            if !state.registration.is_welcome {
                return Err(Ended::Broke(tr("the server did not let you in").into()));
            }
            self.enter(state);
        }
        while let Some(line) = state.queue.next(now) {
            sender.send(&line).await.map_err(Ended::Broke)?;
        }
        let is_due = state.news_due.is_some_and(|due| now >= due);
        if state.is_in && (is_due || state.news.len() >= MAX_TOGETHER) {
            self.tell(state);
        }
        if state.is_asked && now >= state.heard + QUIET + TO_ANSWER {
            return Err(Ended::Broke(tr("the server does not answer any more").into()));
        }
        if !state.is_asked && now >= state.heard + QUIET {
            state.is_asked = true;
            sender.send("PING :salmos").await.map_err(Ended::Broke)?;
        }
        Ok(())
    }

    fn tell(&self, state: &mut State) {
        state.news_due = None;
        let lines = std::mem::take(&mut state.news);
        if !lines.is_empty() {
            (self.hear)(ChatNews::Lines { at_ms: now_ms(), lines });
        }
    }

    /// Some services repeat what they heard.
    fn hidden(&self, line: &str) -> String {
        match self.password.filter(|password| password.len() >= MIN_HIDDEN) {
            Some(password) => line.replace(password, "********"),
            None => line.into(),
        }
    }
}

impl State<'_> {
    fn keep(&mut self, line: String) {
        self.news.push(line);
        self.news_due.get_or_insert_with(|| Instant::now() + TOGETHER);
    }

    /// When something has to be done although nobody says anything.
    fn next_due(&self) -> Instant {
        let quiet = self.heard + if self.is_asked { QUIET + TO_ANSWER } else { QUIET };
        let entering = (!self.is_in).then_some(self.until);
        let telling = self.news_due.filter(|_| self.is_in);
        let dues = [entering, telling, self.queue.due()];
        dues.into_iter().flatten().fold(quiet, Instant::min)
    }
}

fn now_ms() -> u64 {
    // A clock before 1970 is broken, and then any time is as good as another.
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}
