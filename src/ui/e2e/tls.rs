//! Puts TLS in front of a test broker.

use std::{
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use rcgen::{CertifiedKey, generate_simple_self_signed};
use tokio::{net::TcpStream, sync::oneshot};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    },
};

use super::broker::Broker;

/// Accepts TLS connections and passes what they say on to a broker.
pub struct TlsDoor {
    pub port: u16,
    pub certificate: CertificateDer<'static>,
    interruptions: Arc<AtomicUsize>,
    /// Closing this channel stops the thread and its connections.
    _stop: oneshot::Sender<()>,
}

impl TlsDoor {
    /// `name` is the host the certificate is for.
    pub fn start(broker: &Broker, name: &str) -> Self {
        let CertifiedKey { cert, signing_key } =
            generate_simple_self_signed([name.to_owned()]).unwrap();
        let certificate = cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(signing_key.serialize_der());
        let config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key.into())
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let interruptions = Arc::new(AtomicUsize::new(0));
        let (stop, stopped) = oneshot::channel();
        let serve = serve(listener, config, broker.port, interruptions.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                tokio::select! {
                    _ = stopped => {}
                    _ = serve => {}
                }
            });
        });
        Self {
            port,
            certificate,
            interruptions,
            _stop: stop,
        }
    }

    /// Cuts the next connections in the middle of the TLS handshake.
    pub fn interrupt_handshakes(&self, count: usize) {
        self.interruptions.store(count, Ordering::SeqCst);
    }

    /// Handshakes that still have to be cut.
    pub fn interruptions_left(&self) -> usize {
        self.interruptions.load(Ordering::SeqCst)
    }
}

async fn serve(
    listener: TcpListener,
    config: ServerConfig,
    broker: u16,
    interruptions: Arc<AtomicUsize>,
) {
    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    while let Ok((stream, _)) = listener.accept().await {
        let left = interruptions.load(Ordering::SeqCst);
        if left > 0 {
            // Read the start of the handshake, then hang up.
            let _ = stream.readable().await;
            let _ = stream.try_read(&mut [0; 4096]);
            interruptions.store(left - 1, Ordering::SeqCst);
            continue;
        }
        let acceptor = acceptor.clone();
        tokio::spawn(async move {
            // An error only means that one side is gone.
            let mut client = acceptor.accept(stream).await?;
            let mut broker = TcpStream::connect(("127.0.0.1", broker)).await?;
            tokio::io::copy_bidirectional(&mut client, &mut broker).await
        });
    }
}
