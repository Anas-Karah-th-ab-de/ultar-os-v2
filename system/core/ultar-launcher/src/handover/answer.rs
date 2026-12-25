//! Answering the launcher's bus calls about files: decoding, the descriptor in and out (moved unchanged out of `handover.rs`).

use super::*;

impl Handover {
    pub(super) fn answer_receive(&self, request: IncomingRequest) -> Result<(), BusError> {
        let call = match decoded::<FileReceive>(&request) {
            Ok(call) => call,
            Err(code) => return request.fail(code),
        };
        let caller = request.caller().to_owned();
        match self.receive(&caller, &call.name, call.size, &call.folder) {
            Ok((file, reply)) => {
                let sent = request.reply_with_fds(&reply, &[file.as_fd()]);
                if sent.is_err() {
                    let _ = self.keep(&caller, reply.ticket, false);
                }
                sent
            }
            Err(refusal) => request.fail(refusal.code()),
        }
    }

    pub(super) fn answer_send(&self, request: IncomingRequest) -> Result<(), BusError> {
        let caller = request.caller().to_owned();
        match decoded::<FileSend>(&request).map(|call| self.send(&caller, &call.ticket)) {
            Ok(Ok((file, reply))) => request.reply_with_fds(&reply, &[file.as_fd()]),
            Ok(Err(refusal)) => request.fail(refusal.code()),
            Err(code) => request.fail(code),
        }
    }

    /// The caller of `request` and the one descriptor it came with (`None`: not exactly
    /// one).
    pub(super) fn with_fd(request: &mut IncomingRequest) -> (String, Option<OwnedFd>) {
        let mut fds = request.take_fds();
        let fd = fds.pop().filter(|_| fds.is_empty());
        (request.caller().to_owned(), fd)
    }

    /// Answers a call that comes with exactly one descriptor.
    pub(super) fn respond_fd<C: Call>(
        mut request: IncomingRequest,
        answer: impl FnOnce(&str, C, &OwnedFd) -> Result<C::Reply, Refusal>,
    ) -> Result<(), BusError> {
        let (caller, Some(fd)) = Self::with_fd(&mut request) else {
            return request.fail(Refusal::Invalid.code());
        };
        request.respond::<C>(|call| answer(&caller, call, &fd).map_err(Refusal::code))
    }

    pub(super) fn answer_save_begin(&self, mut request: IncomingRequest) -> Result<(), BusError> {
        let (caller, Some(fd)) = Self::with_fd(&mut request) else {
            return request.fail(Refusal::Invalid.code());
        };
        if let Err(code) = decoded::<SaveBegin>(&request) {
            return request.fail(code);
        }
        match self.save_begin(&caller, &fd) {
            Ok((copy, reply)) => {
                let sent = request.reply_with_fds(&reply, &[copy.as_fd()]);
                if sent.is_err() {
                    let _ = self.save_end(&caller, reply.ticket, false);
                }
                sent
            }
            Err(refusal) => request.fail(refusal.code()),
        }
    }

    /// Answers `file_offer` of an app that has the areas `own` itself: with one descriptor, or
    /// without one for a place the person chose ([`FileOffer::place`]).
    pub fn answer_offer(&self, mut request: IncomingRequest, own: &[String]) {
        let fds = request.take_fds();
        let caller = request.caller().to_owned();
        let offer = |call: FileOffer| match fds.as_slice() {
            [] => self.offer((&caller, own), &call, None),
            [fd] => self.offer((&caller, own), &call, Some(fd)),
            _ => Err(Refusal::Invalid),
        };
        let _ = request.respond::<FileOffer>(|call| offer(call).map_err(Refusal::code));
    }

    /// Answers `file_ticket`, `file_send`, `file_receive`, `file_keep`, `pick`,
    /// `pick_ticket`, `pick_place`, `file_offer`, `file_offer_arm`, `file_discard`,
    /// `save_begin` and `save_end`.
    pub fn answer(&self, request: IncomingRequest, start_picker: &StartPicker<'_>) {
        let _ = match request.method() {
            "file_offer" => return self.answer_offer(request, &[]),
            "file_offer_arm" => request.respond::<FileOfferArm>(|_| Ok(self.arm())),
            "file_discard" => {
                Self::respond_fd::<FileDiscard>(request, |caller, _, fd| self.discard(caller, fd))
            }
            "save_begin" => self.answer_save_begin(request),
            "save_end" => {
                let caller = request.caller().to_owned();
                request.respond::<SaveEnd>(|call| {
                    self.save_end(&caller, call.ticket, call.keep)
                        .map_err(Refusal::code)
                })
            }
            "file_send" => self.answer_send(request),
            "file_ticket" => request.respond::<FileTicket>(|call| {
                self.ticket(&call.service, &call.place)
                    .map_err(Refusal::code)
            }),
            "file_receive" => self.answer_receive(request),
            "file_keep" => {
                let caller = request.caller().to_owned();
                request.respond::<FileKeep>(|call| {
                    self.keep(&caller, call.ticket, call.keep)
                        .map_err(Refusal::code)
                })
            }
            "pick" | "pick_ticket" | "pick_place" => return self.pick(request, start_picker),
            _ => request.fail(ErrorCode::UnknownMethod),
        };
    }
}
