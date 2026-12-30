package com.qck.bedboard;

import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.Collections;

/** A test-only Link peer. No game, account or external service is involved. */
public final class PairProbe implements Link.Portal {
    private String Pending;
    private boolean Offered;
    @Override public void Tick(boolean Connected) {}
    @Override public void Clear() { Pending = null; }
    @Override public String Poll() {
        String Result = Pending;
        Pending = null;
        return Result;
    }
    @Override public void Offer(String Binding) {
        if (Offered) return;
        Offered = true;
        Pending = "!" + Binding + " aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa " + String.join("", Collections.nCopies(64, "5"));
    }
    public static void main(String[] Args) throws Exception {
        PairProbe Probe = new PairProbe();
        Link Sender = new Link(Paths.get(Args[0]), null, Probe);
        Thread Worker = Sender.Start();
        try {
            for (int I = 0; I < 350 && !Files.exists(Paths.get(Args[0], "Done")); I++) Thread.sleep(20);
            if (!Probe.Offered || !Sender.Ready()) throw new AssertionError("Expected a pairing offer");
        } finally {
            Worker.interrupt();
            Worker.join(3000);
        }
    }
}
