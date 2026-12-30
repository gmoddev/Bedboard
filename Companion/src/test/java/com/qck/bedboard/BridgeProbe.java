package com.qck.bedboard;

import java.nio.file.Paths;
import java.util.Arrays;

/** Runs in a child JVM on the test machine, connecting to the actual Rust listener. */
public final class BridgeProbe {
    private BridgeProbe() {}

    public static void main(String[] Args) throws Exception {
        Link Sender = new Link(Paths.get(Args[0]));
        Round Match = new Round();
        Match.Observe("Coral", "BED WARS", Arrays.asList("Players: 8/8", "Starting in 2s", "Map: Airshow", "Mode: Solo"));
        Sender.Publish(Match.Snapshot(null));
        Thread Worker = Sender.Start();
        try {
            for (int I = 0; I < 350 && !Sender.Ready(); I++) Thread.sleep(20);
            if (!Sender.Ready()) throw new IllegalStateException("Pairing failed");
            Player Local = new Player("Coral", "11111111111141118111111111111111", "Red", "", true, true);
            Player Rival = new Player("North", "22222222222242228222222222222222", "Blue", "", true, false);
            Player Late = new Player("Pebble", "33333333333343338333333333333333", "Pink", "", true, false);
            Match.Announce("Protect your bed and destroy the enemy beds.");
            Match.Observe("Coral", "BED WARS", Arrays.asList("R Red: \u2714 YOU", "B Blue: \u2714", "P Pink: \u2714", "Beds Broken: 2"));
            Match.Merge(Arrays.asList(Local, Rival));
            Sender.Publish(Match.Snapshot(null));
            Match.Merge(Arrays.asList(Local, Late, Rival));
            Sender.Publish(Match.Snapshot(Match.Chat("Pebble was hit off by Coral.", 1000)));
            Match.Merge(Arrays.asList(Local, Late));
            Sender.Publish(Match.Snapshot(Match.Chat("Coral was North's final #23. FINAL KILL!", 2100)));
            // A third-party final can follow the tab removal. It must not
            // generate a local event or erase the previous local final.
            Combat ThirdParty = Match.Chat("North was knocked into the void by Pebble. FINAL KILL!", 3250);
            if (ThirdParty != null || !Match.Changed()) throw new IllegalStateException("Expected roster-only final");
            Sender.Publish(Match.Snapshot(null));
            Match.Chat("1st Killer - Pebble - 9", 4400);
            Sender.Publish(Match.Snapshot(null));
            for (int I = 0; I < 250 && !java.nio.file.Files.exists(Paths.get(Args[0], "Done")); I++) {
                Thread.sleep(20);
            }
            if (!java.nio.file.Files.exists(Paths.get(Args[0], "Done"))) throw new IllegalStateException("Test deadline");
        } finally {
            Worker.interrupt();
            Worker.join(3000);
        }
    }
}
