package com.qck.bedboard;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;

/** Run only in the worker's disposable profile, from the actual packaged JAR. */
public final class StartProbe {
    private StartProbe() {}

    private static void Check(boolean Value, String Name) {
        if (!Value) throw new AssertionError(Name);
    }

    private static void Await(Link Worker, boolean Ready) throws Exception {
        for (int I = 0; I < 450 && Worker.Ready() != Ready; I++) Thread.sleep(20);
        Check(Worker.Ready() == Ready, Ready ? "Auto-start did not pair" : "Dashboard did not close");
    }

    public static void main(String[] Args) throws Exception {
        Path Root = Paths.get("").toAbsolutePath().normalize();
        Path Local = Paths.get(System.getenv("LOCALAPPDATA")).toAbsolutePath().normalize();
        Check(Local.equals(Root.resolve("Fixture User/AppData/Local")) &&
                Files.isRegularFile(Root.resolve("Probe.marker")) &&
                !Files.exists(Local.resolve("qck/Bedboard/Data")), "Expected a fresh test profile");
        Path Jar = Paths.get(Args[0]);
        Path Data = Local.resolve("qck/Bedboard/Data");
        Files.createDirectories(Data);
        Path Settings = Data.resolve("Settings.json");
        Files.write(Settings, "{\"Version\":1,\"AutoLaunch\":0}".getBytes(StandardCharsets.UTF_8));
        Object Off = new Object();
        Object First = new Object();
        Object Next = new Object();
        Link Sender = Link.Local(Jar);
        Thread Worker = Sender.Start();
        try {
            Check(!Sender.Observe(null, null), "Menu is not a server");
            Check(Sender.Observe("mc.hypixel.net", Off), "Detected Hypixel while disabled");
            Thread.sleep(450);
            Check(!Files.exists(Data.resolve("Running.lock")), "Disabled launcher opened a process");
            Sender.Observe(null, null);
            Files.write(Settings, "{\"Version\":1,\"AutoLaunch\":1}".getBytes(StandardCharsets.UTF_8));
            Check(!Sender.Observe("mc.hypixel.net", null), "Do not open before joining a world");
            Check(!Sender.Observe("mc.hypixel.net.example", Off), "Wrong server");
            Thread.sleep(450);
            Check(!Files.exists(Data.resolve("Running.lock")), "A non-Hypixel connection opened Bedboard");
            Files.write(Data.resolve("Link.txt"), "stale".getBytes(StandardCharsets.US_ASCII));
            for (int I = 1; I <= 2; I++) {
                Object PlayerConnection = I == 1 ? First : Next;
                Check(Sender.Observe("MC.HYPIXEL.NET:25565", PlayerConnection), "Confirmed Hypixel connection");
                Await(Sender, true);
                Check(Launch.Running(Data), "Windows app lock not detected");
                Launch OtherClient = new Launch(Data, Jar);
                OtherClient.Observe(new Object(), false);
                Check(!OtherClient.TryOpen(), "Second client launched a duplicate");
                Sender.Observe("mc.hypixel.net", PlayerConnection);
                Files.write(Root.resolve("Ready" + I), new byte[]{1});
                Await(Sender, false);
                for (int J = 0; J < 100 && (Launch.Running(Data) || Files.exists(Data.resolve("Link.txt"))); J++) {
                    Thread.sleep(20);
                }
                Check(!Launch.Running(Data) && !Files.exists(Data.resolve("Link.txt")), "Stale link after clean exit");
                Sender.Observe(null, null);
                Sender.Observe("mc.hypixel.net", PlayerConnection);
                Thread.sleep(500);
                Check(!Launch.Running(Data) && !Sender.Ready(), "Manual exit must last through a world transition");
                if (I == 1) {
                    // The existing companion and Java connection survive an app-only update.
                    // A manually resumed app also works when automatic launch is disabled.
                    Files.write(Settings, "{\"Version\":1,\"AutoLaunch\":0}".getBytes(StandardCharsets.UTF_8));
                    Player Own = new Player("Pebble", "00000000000000000000000000000017", "Blue", "", true, true);
                    Sender.Publish(new Round.Frame("Playing", 17L, java.util.Collections.singletonList(Own), null));
                    Files.write(Root.resolve("Resume.ready"), new byte[]{1});
                    Await(Sender, true);
                    Check(Launch.Running(Data), "Resumed app not detected");
                    Sender.Observe("mc.hypixel.net", PlayerConnection);
                    Sender.Publish(new Round.Frame("Ended", 17L, java.util.Collections.<Player>emptyList(), null));
                    Thread.sleep(300);
                    Check(Sender.Ready(), "Resumed app rejected a companion frame");
                    Files.write(Root.resolve("Resume.paired"), new byte[]{1});
                    Await(Sender, false);
                    for (int J = 0; J < 100 && (Launch.Running(Data) || Files.exists(Data.resolve("Link.txt"))); J++) {
                        Thread.sleep(20);
                    }
                    Check(!Launch.Running(Data), "Resumed app did not exit");
                    Files.write(Settings, "{\"Version\":1,\"AutoLaunch\":1}".getBytes(StandardCharsets.UTF_8));
                }
                Sender.Observe(null, null);
            }
            Check(!Files.exists(Data.resolve("Usage.json")), "Opening the app alone must never use the API");
            Files.write(Root.resolve("Startup.passed"), new byte[]{1});
        } finally {
            Worker.interrupt();
            Worker.join(3000);
        }
    }
}
