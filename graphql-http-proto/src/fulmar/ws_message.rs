//! Whole WebSocket messages, out of the events of websocket-proto's connection.

use ::fulmar::proto::websocket::{
  connection::Event,
  message::{Message, MessageAssembler, TextBuf},
};

/// The text of one whole message.
///
/// It has no `Debug`: a client's message may carry a password or a token.
pub(crate) struct WsText(TextBuf);

impl WsText {
  pub(crate) fn as_str(&self) -> &str {
    self.0.as_str()
  }

  pub(crate) fn len(&self) -> usize {
    self.0.len()
  }
}

/// One whole message.
pub(crate) enum Assembled {
  Text(WsText),
  /// A binary message, whose octets are dropped: nothing here reads one.
  Binary,
}

/// The events of a message came in an order that websocket-proto never gives them in, or were more
/// than it lets through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AssembleFault;

/// Folds the events of one connection into whole messages.
pub(crate) struct WsAssembler {
  inner: MessageAssembler,
  /// Whether a non-skipped fragmented message has started and not yet ended or been abandoned.
  in_message: bool,
}

impl WsAssembler {
  /// An assembler of messages that are at most `max_message` octets long.
  pub(crate) fn new(max_message: usize) -> Self {
    Self {
      inner: MessageAssembler::new(max_message),
      in_message: false,
    }
  }

  /// Takes one event, and gives the message that ends with it. Every event of the connection goes
  /// through here, since some end a message that will never be whole.
  pub(crate) fn push(&mut self, event: &Event<'_>) -> Result<Option<Assembled>, AssembleFault> {
    let result = self.inner.push(event);
    match (&result, event) {
      (Ok(None), Event::MessageStart(start)) if !start.skipped() => self.in_message = true,
      (Ok(Some(_)) | Err(_), _)
      | (
        Ok(None),
        Event::MessageEnd | Event::MessageAbandoned | Event::CloseReceived(_) | Event::Closed(_),
      ) => self.in_message = false,
      _ => {}
    }
    match result {
      Ok(Some(Message::Text(text))) => Ok(Some(Assembled::Text(WsText(text)))),
      Ok(Some(Message::Binary(_))) => Ok(Some(Assembled::Binary)),
      Ok(None) => Ok(None),
      Err(_) => Err(AssembleFault),
    }
  }

  /// Whether a message is currently being assembled, including after an empty initial fragment.
  pub(crate) const fn in_message(&self) -> bool {
    self.in_message
  }

  /// How many octets it holds of a message that is not whole yet.
  pub(crate) fn in_flight(&self) -> usize {
    self.inner.buffered()
  }

  /// Forgets the message it holds a part of.
  pub(crate) fn reset(&mut self) {
    self.inner.reset();
    self.in_message = false;
  }
}

#[cfg(all(test, feature = "std"))]
mod tests;
