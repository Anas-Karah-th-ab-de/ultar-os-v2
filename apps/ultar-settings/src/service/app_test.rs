//! The test mode for one's own applications (`ultar-apptestd`, OFFEN-PLAN 5.16) as a port: over
//! the bus ([`BusAppTest`]) and for tests ([`AppTestWorld`]). The service asks an administrator
//! in the system dialog before anything goes out; here nothing is decided.

use super::asking::Asking;
use super::bus::{call, CALL_TIMEOUT};
use super::{PortError, PortResult};
use std::time::Duration;
use ultar_bus::messages::apptest::{ReadReport, Report, StartTest, Started, StopTest, TestState};
use ultar_bus::{Client, TypedSubscription};

/// How long the service may take to look a name up before it says that it asks.
const LOOK_UP: Duration = Duration::from_secs(30);

/// What the page asks of the test mode.
pub trait AppTestPort {
    /// The test that runs or the last one (`Err`: no test mode on this device). The call wakes
    /// the service.
    fn report(&mut self) -> PortResult<Report>;
    /// What `apptest.state` said since the last look.
    fn told(&mut self) -> Option<TestState>;
    /// Asks for a test; the service's answer comes later ([`AppTestPort::started`]).
    fn start(&mut self, wish: StartTest) -> PortResult<()>;
    /// That answer, once it is there.
    fn started(&mut self) -> Option<PortResult<Started>>;
    /// Ends the test.
    fn stop(&mut self) -> PortResult<()>;
}

/// `apptest` over the bus.
pub struct BusAppTest {
    client: Client,
    states: Option<TypedSubscription<TestState>>,
    asking: Asking<Started>,
}

impl BusAppTest {
    /// Follows `apptest.state` over `client`.
    pub fn new(client: &Client) -> BusAppTest {
        BusAppTest {
            client: client.clone(),
            states: client.subscribe().ok(),
            asking: Asking::default(),
        }
    }
}

impl AppTestPort for BusAppTest {
    fn report(&mut self) -> PortResult<Report> {
        call(&self.client, &ReadReport {}, CALL_TIMEOUT)
    }

    fn told(&mut self) -> Option<TestState> {
        let states = self.states.as_ref()?;
        let mut last = None;
        while let Ok(Some(state)) = states.try_recv() {
            last = Some(state);
        }
        last
    }

    fn start(&mut self, wish: StartTest) -> PortResult<()> {
        if self.asking.busy() {
            return Err(PortError::Failed);
        }
        let client = self.client.clone();
        self.asking
            .begin("app-test", move || call(&client, &wish, LOOK_UP))
    }

    fn started(&mut self) -> Option<PortResult<Started>> {
        self.asking.answer()
    }

    fn stop(&mut self) -> PortResult<()> {
        call(&self.client, &StopTest {}, CALL_TIMEOUT).map(|_| ())
    }
}

/// The test mode of the test world.
#[derive(Debug, Clone, Default)]
pub struct AppTestWorld {
    /// The report (`None`: no such service).
    pub report: Option<Report>,
    /// A state not taken yet.
    pub told: Option<TestState>,
    /// The answer to a wish, once there is one.
    pub answer: Option<Started>,
    /// The wish that waits for it.
    pub asked: Option<StartTest>,
}

impl AppTestWorld {
    /// The answer to the wish (tests).
    pub fn take(&mut self) -> Option<PortResult<Started>> {
        self.asked.as_ref()?;
        let answer = self.answer.take()?;
        self.asked = None;
        Some(Ok(answer))
    }
}
