//! A control loop written against a trait of its own, with the simulated network behind it.
//!
//! A loop that talks to a real client makes calls to it, and may never see a message. It can name the
//! few calls it makes in a trait of its own, and be simulated by putting messages behind them. This
//! file has the simulated half; the real half would implement the same trait over the real client.
//!
//! `real_network.rs` is the other way: a loop that sends messages, over a real `Network`.
//!
//! Run it with `cargo run --example own_trait`.

use core::time::Duration;

use chronoloop::clock::Clock;
use chronoloop::executor::{Executor, ExecutorError};
use chronoloop::net::{Endpoint, Network, NodeId, VirtualNetwork};
use chronoloop::rng::SeededRng;

// ANCHOR: trait
/// The calls the control loop makes, whoever answers them.
trait Api {
    /// Asks how many replicas are running, or `None` if no answer came.
    async fn running(&self) -> Option<u64>;
}

/// The control loop. It knows nothing about chronoloop's network.
async fn control(api: &impl Api) {
    match api.running().await {
        Some(running) => println!("{running} replicas are running"),
        None => println!("no answer"),
    }
}
// ANCHOR_END: trait

// ANCHOR: simulated
/// The simulated half: the same calls, made over a `VirtualNetwork`.
struct Simulated<C> {
    clock: C,
    endpoint: Endpoint<Message, SeededRng>,
    server: NodeId,
}

/// What travels on the simulated network.
#[derive(Debug, Clone, Copy)]
enum Message {
    Get,
    Running(u64),
}

impl<C: Clock> Api for Simulated<C> {
    async fn running(&self) -> Option<u64> {
        self.endpoint.send(self.server, Message::Get);
        let answer = self
            .clock
            .timeout(Duration::from_secs(1), self.endpoint.recv())
            .await
            .ok()?;
        match answer.into_message() {
            Message::Running(running) => Some(running),
            Message::Get => None,
        }
    }
}
// ANCHOR_END: simulated

fn main() -> Result<(), ExecutorError> {
    let mut executor = Executor::new();
    let network = VirtualNetwork::new(executor.handle(), SeededRng::from_seed(7));
    let controller = network.add_node();
    let server = network.add_node();

    let api = Simulated {
        clock: executor.handle(),
        endpoint: controller,
        server: server.id(),
    };
    executor.spawn(async move {
        let request = server.recv().await;
        server.send(request.sender(), Message::Running(3));
    });
    executor.spawn(async move { control(&api).await });
    executor.run()
}
