//! One control loop, run in a simulation and then over real sockets.
//!
//! The loop and its server ask for a `Clock` and a `Network` and never say which. The first run
//! hands them chronoloop's simulated ones. The second hands them the wall clock and UDP sockets on
//! this machine, implemented here with the standard library alone.
//!
//! Run it with `cargo run --example real_network`.

use core::future::Future;
use core::pin::{Pin, pin};
use core::task::{Context, Poll, Waker};
use core::time::Duration;
use std::collections::BTreeMap;
use std::error::Error;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::rc::Rc;
use std::thread;
use std::time::Instant;

use chronoloop::clock::{Clock, VirtualTime};
use chronoloop::executor::{Executor, ExecutorError};
use chronoloop::net::{Delivery, Network, NodeId, VirtualNetwork};
use chronoloop::rng::SeededRng;

/// How long the controller waits for an answer, and how many times it asks.
const PATIENCE: Duration = Duration::from_secs(1);
const ATTEMPTS: u32 = 3;

/// How long the server waits for a request before it stops.
const QUIET: Duration = Duration::from_secs(2);

// ANCHOR: loop
/// What travels between the controller and the server.
#[derive(Debug, Clone, Copy)]
enum Message {
    /// How many replicas are running?
    Get,
    /// This many are.
    Running(u8),
}

/// The control loop. It does not know which clock or which network it has.
async fn control<C, N>(clock: &C, api: &N, server: NodeId)
where
    C: Clock,
    N: Network<Message = Message>,
{
    for _ in 0..ATTEMPTS {
        api.send(server, Message::Get);
        if let Ok(answer) = clock.timeout(PATIENCE, api.recv()).await
            && let Message::Running(running) = answer.message()
        {
            println!("{} says {running} replicas are running", answer.sender());
            return;
        }
    }
    println!("no answer");
}

/// The server, which knows no more than the controller does.
async fn serve<C, N>(clock: &C, api: &N)
where
    C: Clock,
    N: Network<Message = Message>,
{
    while let Ok(request) = clock.timeout(QUIET, api.recv()).await {
        if let Message::Get = request.message() {
            api.send(request.sender(), Message::Running(3));
        }
    }
}
// ANCHOR_END: loop

/// Runs both over the simulated network.
fn simulated() -> Result<(), ExecutorError> {
    let mut executor = Executor::new();
    let network = VirtualNetwork::new(executor.handle(), SeededRng::from_seed(7));
    let (controller, server) = (network.add_node(), network.add_node());
    let address = server.id();

    let clock = executor.handle();
    executor.spawn(async move { serve(&clock, &server).await });
    let clock = executor.handle();
    executor.spawn(async move { control(&clock, &controller, address).await });
    executor.run()
}

// ANCHOR: real
/// One node of a real network: a socket, and the address of every node.
struct Udp {
    id: NodeId,
    socket: Rc<UdpSocket>,
    nodes: Rc<BTreeMap<NodeId, SocketAddr>>,
}

/// The wait for a message on a real socket.
struct UdpRecv {
    socket: Rc<UdpSocket>,
    nodes: Rc<BTreeMap<NodeId, SocketAddr>>,
}

impl Network for Udp {
    type Message = Message;
    type Recv = UdpRecv;

    fn id(&self) -> NodeId {
        self.id
    }

    fn send(&self, to: NodeId, message: Message) {
        let bytes = match message {
            Message::Get => [0, 0],
            Message::Running(running) => [1, running],
        };
        // A send cannot fail here any more than in a simulation. One that does is a lost message,
        // which the controller already has an answer for.
        if let Some(address) = self.nodes.get(&to)
            && let Err(error) = self.socket.send_to(&bytes, address)
        {
            eprintln!("a message to {to} was lost: {error}");
        }
    }

    fn recv(&self) -> UdpRecv {
        UdpRecv {
            socket: Rc::clone(&self.socket),
            nodes: Rc::clone(&self.nodes),
        }
    }
}

impl Future for UdpRecv {
    type Output = Delivery<Message>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        let mut bytes = [0; 2];
        // The socket does not block, so an error means there is nothing to read yet.
        while let Ok((2, address)) = self.socket.recv_from(&mut bytes) {
            let message = match bytes {
                [0, _] => Message::Get,
                [_, running] => Message::Running(running),
            };
            // Anyone can send to a socket. Only the nodes this network knows are heard.
            if let Some((sender, _)) = self.nodes.iter().find(|(_, known)| **known == address) {
                return Poll::Ready(Delivery::new(*sender, message));
            }
        }
        Poll::Pending
    }
}
// ANCHOR_END: real

/// The wall clock, counted from the moment it was made.
#[derive(Clone, Copy)]
struct WallClock(Instant);

/// The wait for an instant on the wall clock.
struct Until {
    clock: WallClock,
    deadline: VirtualTime,
}

impl Clock for WallClock {
    type Sleep = Until;

    fn now(&self) -> VirtualTime {
        VirtualTime::ZERO.saturating_add(self.0.elapsed())
    }

    fn sleep_until(&self, deadline: VirtualTime) -> Until {
        Until {
            clock: *self,
            deadline,
        }
    }
}

impl Future for Until {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.clock.now() >= self.deadline {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// Runs a future to its end, asking it every millisecond whether it has got there.
///
/// A real program would use its async runtime here, and wake up only when a socket or a timer does.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

/// Opens a socket on this machine that does not block, and says where it is.
fn open() -> io::Result<(UdpSocket, SocketAddr)> {
    let socket = UdpSocket::bind("127.0.0.1:0")?;
    socket.set_nonblocking(true)?;
    let address = socket.local_addr()?;
    Ok((socket, address))
}

/// Runs both over real sockets, each on a thread of its own.
fn real() -> io::Result<()> {
    let (controller, server) = (NodeId::from_index(0), NodeId::from_index(1));
    let (controller_socket, controller_address) = open()?;
    let (server_socket, server_address) = open()?;
    let nodes = BTreeMap::from([(controller, controller_address), (server, server_address)]);
    let clock = WallClock(Instant::now());

    let known = nodes.clone();
    thread::scope(|threads| {
        threads.spawn(move || {
            let api = Udp {
                id: server,
                socket: Rc::new(server_socket),
                nodes: Rc::new(known),
            };
            block_on(serve(&clock, &api));
        });
        let api = Udp {
            id: controller,
            socket: Rc::new(controller_socket),
            nodes: Rc::new(nodes),
        };
        block_on(control(&clock, &api, server));
    });
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("simulated:");
    simulated()?;
    println!("over UDP:");
    real()?;
    Ok(())
}
