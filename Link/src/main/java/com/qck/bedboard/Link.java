package com.qck.bedboard;

import com.google.gson.Gson;
import java.io.BufferedInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Proxy;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Collections;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.regex.Pattern;

/** A single daemon owns all file and loopback I/O. No raw chat, addresses, or API settings go over it. */
final class Link implements Runnable {
    private static final Pattern Endpoint = Pattern.compile("[0-9]{1,5} [a-f0-9]{32}");
    private final ArrayBlockingQueue<Round.Frame> Mail = new ArrayBlockingQueue<>(16);
    private volatile Round.Frame Current = new Round.Frame("Idle", 0, Collections.<Player>emptyList(), null);
    private final Path Directory;
    private final Launch Dashboard;
    private final Gson Json = new Gson();
    private volatile boolean Paired;
    private final Portal Service;

    interface Portal {
        void Tick(boolean Connected);
        void Offer(String Binding);
        String Poll();
        void Clear();
    }

    Link(Path Data) { this(Data, null); }

    Link(Path Data, Path Jar) { this(Data, Jar, null); }

    Link(Path Data, Path Jar, Portal Service) {
        this.Service = Service;
        Directory = Data;
        Dashboard = new Launch(Data, Jar);
    }

    boolean Observe(String Host, Object Play) {
        boolean OnHypixel = Play != null && Round.IsHypixel(Host);
        Dashboard.Observe(OnHypixel ? Play : null, Paired);
        if (Service != null) Service.Tick(Paired && OnHypixel);
        return OnHypixel;
    }

    boolean Ready() { return Paired; }

    static Link Local(Path Jar) {
        String Base = System.getenv("LOCALAPPDATA");
        if (Base == null || Base.isEmpty()) return null;
        Portal Portal;
        try {
            Portal = DashboardBuild.Portal();
        } catch (RuntimeException | LinkageError Unavailable) {
            // Custom clients can omit a Forge feature. Preserve the local transport.
            Portal = null;
        }
        return new Link(Paths.get(Base, "qck", "Bedboard", "Data"), Jar, Portal);
    }

    Thread Start() {
        Thread Worker = new Thread(this, "Bedboard-Link");
        Worker.setDaemon(true);
        Worker.start();
        return Worker;
    }

    synchronized void Publish(Round.Frame Frame) {
        Current = Frame.WithoutEvent();
        if (!Mail.offer(Frame)) {
            Mail.poll();
            Mail.offer(Frame);
        }
    }

    private synchronized Round.Frame Fresh() {
        Mail.clear();
        return Current;
    }

    private void Send(OutputStream Out, BufferedInputStream In, String Line) throws IOException {
        byte[] Bytes = Line.getBytes(StandardCharsets.UTF_8);
        if (Bytes.length > 65535) throw new IOException("Oversized frame");
        Out.write(Bytes);
        Out.write('\n');
        Out.flush();
        int Ack = In.read();
        if (Ack == '1') return;
        if (Service != null && Ack == 'X') {
            Service.Clear();
            return;
        }
        if (Service != null && Ack == 'P') {
            StringBuilder Binding = new StringBuilder(64);
            for (int I = 0; I < 64; I++) {
                int C = In.read();
                if (!(C >= '0' && C <= '9' || C >= 'a' && C <= 'f')) throw new IOException("Invalid offer");
                Binding.append((char) C);
            }
            Service.Offer(Binding.toString());
            return;
        }
        throw new IOException("Peer unavailable");
    }

    private void Connect() throws IOException, InterruptedException {
        Path File = Directory.resolve("Link.txt");
        if (!Files.isRegularFile(File) || Files.size(File) > 64) return;
        byte[] Buffer = new byte[65];
        int Size;
        try (java.io.InputStream Input = Files.newInputStream(File)) {
            Size = Input.read(Buffer);
        }
        if (Size <= 0 || Size >= Buffer.length) return;
        String Record = new String(Buffer, 0, Size, StandardCharsets.US_ASCII).trim();
        if (!Endpoint.matcher(Record).matches()) return;
        String[] Pair = Record.split(" ");
        int Port = Integer.parseInt(Pair[0]);
        if (Port < 1024 || Port > 65535) return;
        try (Socket Client = new Socket(Proxy.NO_PROXY)) {
            Client.connect(new InetSocketAddress(InetAddress.getByAddress(new byte[]{127, 0, 0, 1}), Port), 600);
            Client.setSoTimeout(2200);
            Client.setTcpNoDelay(true);
            OutputStream Out = Client.getOutputStream();
            BufferedInputStream In = new BufferedInputStream(Client.getInputStream());
            Send(Out, In, (Service == null ? "Bedboard/1 " : "Bedboard/2 ") + Pair[1]);
            Send(Out, In, Json.toJson(Fresh()));
            Paired = true;
            Dashboard.Paired();
            while (!Thread.currentThread().isInterrupted()) {
                String Control = Service == null ? null : Service.Poll();
                if (Control != null) Send(Out, In, Control);
                Round.Frame Next = Mail.poll(Service == null ? 2000 : 650, TimeUnit.MILLISECONDS);
                Send(Out, In, Next == null ? "." : Json.toJson(Next));
            }
        } finally {
            Paired = false;
            if (Service != null) Service.Clear();
        }
    }

    @Override public void run() {
        try {
            while (!Thread.currentThread().isInterrupted()) {
                try {
                    Connect();
                } catch (IOException | SecurityException Ignored) {
                    // The dashboard can be closed or restarted independently.
                }
                // Attempt normal pairing first. A manual app close leaves the
                // current server session handled until a genuine reconnection.
                Dashboard.Await(Dashboard.TryOpen() ? 180 : 1800);
            }
        } catch (InterruptedException Stopped) {
            Thread.currentThread().interrupt();
        }
    }
}
