package com.qck.bedboard;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.concurrent.atomic.AtomicReference;

/** Runs the packaged sign-in code against the disposable integration server. */
public final class ServiceProbe implements Link.Portal, SignIn.Transport {
    private final int Port;
    private final Path Folder;
    private final AtomicReference<String> Pending = new AtomicReference<>();
    private boolean Started;
    private volatile boolean Approved;
    private volatile boolean Failed;

    private ServiceProbe(int Port, Path Folder) {
        this.Port = Port;
        this.Folder = Folder;
    }

    @Override public JsonObject Post(SignIn.Route Route, JsonObject Data, String Bearer) throws IOException {
        URL Url = new URL("http", "127.0.0.1", Port, "/v1/auth/" + Route.Path);
        return Gateway.Submit((HttpURLConnection) Url.openConnection(Proxy.NO_PROXY), Route, Data, Bearer);
    }

    @Override public void Tick(boolean Connected) {}
    @Override public void Clear() {}
    @Override public String Poll() { return Pending.getAndSet(null); }

    @Override public void Offer(String Binding) {
        if (Started) return;
        Started = true;
        Thread Proof = new Thread(() -> {
            try {
                SignIn Login = new SignIn(this, "stats.example.invalid");
                SignIn.Result Result = Login.Verify("aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa", "Juniper", Binding,
                        Id -> Files.write(Folder.resolve("Proof"), Id.getBytes(StandardCharsets.US_ASCII)));
                SignIn.Grant Link = Login.Renew(Result.Link);
                Approved = true;
                Pending.set("!" + Binding + " " + Link.Account + " " + Result.Ticket);
            } catch (Exception Failure) {
                Failed = true;
                Pending.set("!" + Binding + " -");
            }
        }, "Bedboard-Integration");
        Proof.setDaemon(true);
        Proof.start();
    }

    public static void main(String[] Args) throws Exception {
        Path Folder = Paths.get(Args[0]);
        ServiceProbe Client = new ServiceProbe(Integer.parseInt(Args[1]), Folder);
        Link Sender = new Link(Folder, null, Client);
        Thread Worker = Sender.Start();
        try {
            for (int I = 0; I < 1000 && !Client.Failed && !Files.exists(Folder.resolve("Done")); I++) Thread.sleep(20);
            if (!Client.Approved || Client.Failed || !Files.exists(Folder.resolve("Done")))
                throw new AssertionError("Client handshake failed");
        } finally {
            Worker.interrupt();
            Worker.join(3000);
        }
    }
}
