package com.qck.bedboard;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStream;
import java.lang.ref.WeakReference;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardOpenOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.LinkedHashSet;
import java.util.Set;

/** The client thread only signals the connection identity. All I/O is on the link daemon. */
final class Launch {
    private static final int MaxSettings = 8192;
    private static final String AppName = "Bedboard.exe";
    private final Path Directory;
    private final Path Mod;
    private WeakReference<Object> Session = new WeakReference<>(null);
    private boolean Connected;
    private boolean Handled;
    private boolean Warned;

    Launch(Path Data, Path Jar) {
        Directory = Data;
        Mod = Jar;
    }

    // The play handler survives world and lobby changes. Don't hold the old
    // world alive after disconnect, and never rearm just because the app exited.
    synchronized void Observe(Object Play, boolean Paired) {
        Connected = Play != null;
        if (!Connected) return;
        if (Play != Session.get()) {
            Session = new WeakReference<>(Play);
            Handled = false;
        }
        if (Paired) Handled = true;
        if (!Handled) notifyAll();
    }

    synchronized void Paired() {
        if (Connected) Handled = true;
    }

    synchronized void Await(long Millis) throws InterruptedException {
        if (!Connected || Handled || Session.get() == null) wait(Millis);
    }

    synchronized Object Claim() {
        if (!Connected || Handled) return null;
        Handled = true;
        return Session.get();
    }

    private synchronized boolean Current(Object Play) {
        if (!Connected && Session.get() == Play) Handled = false;
        return Connected && Session.get() == Play && !Thread.currentThread().isInterrupted();
    }

    static boolean Enabled(Path Data) {
        Path File = Data.resolve("Settings.json");
        // Bedboard v1.0 settings predate the toggle. Only this preference and
        // the file format version matter. No access to the key or stats files.
        try (InputStream In = Files.newInputStream(File, LinkOption.NOFOLLOW_LINKS)) {
            byte[] Bytes = new byte[MaxSettings + 1];
            int Size = 0;
            while (Size < Bytes.length) {
                int Count = In.read(Bytes, Size, Bytes.length - Size);
                if (Count <= 0) break;
                Size += Count;
            }
            if (Size == 0 || Size > MaxSettings) return false;
            JsonElement Value = new JsonParser().parse(new String(Bytes, 0, Size, StandardCharsets.UTF_8));
            if (!Value.isJsonObject()) return false;
            JsonObject Settings = Value.getAsJsonObject();
            if (!One(Settings.get("Version"))) return false;
            return !Settings.has("AutoLaunch") || One(Settings.get("AutoLaunch"));
        } catch (NoSuchFileException Missing) {
            return true;
        } catch (IOException | RuntimeException Invalid) {
            return false;
        }
    }

    private static boolean One(JsonElement Value) {
        return Value != null && Value.isJsonPrimitive() && Value.getAsJsonPrimitive().isNumber()
                && "1".equals(Value.getAsString());
    }

    static boolean Running(Path Data) {
        try (FileChannel File = FileChannel.open(Data.resolve("Running.lock"), StandardOpenOption.WRITE,
                LinkOption.NOFOLLOW_LINKS); FileLock Lock = File.tryLock()) {
            return Lock == null;
        } catch (NoSuchFileException Missing) {
            return false;
        } catch (IOException | RuntimeException Busy) {
            return true;
        }
    }

    // Pair the JAR with one exact build. A file name alone is insufficient
    // authority to run an external program from a writable mods directory.
    static boolean Matches(Path Exe) {
        if (Exe == null || !Exe.isAbsolute() || Exe.getFileName() == null || !AppName.equalsIgnoreCase(Exe.getFileName().toString())
                || !Files.isRegularFile(Exe, LinkOption.NOFOLLOW_LINKS)) return false;
        try (InputStream In = Files.newInputStream(Exe, LinkOption.NOFOLLOW_LINKS)) {
            MessageDigest Sha = MessageDigest.getInstance("SHA-256");
            byte[] Block = new byte[16384];
            int Read;
            long Length = 0;
            while ((Read = In.read(Block)) != -1) {
                Length += Read;
                if (Length > DashboardBuild.Size) return false;
                Sha.update(Block, 0, Read);
            }
            if (Length != DashboardBuild.Size) return false;
            StringBuilder Text = new StringBuilder(64);
            for (byte B : Sha.digest()) {
                Text.append(Character.forDigit((B >>> 4) & 15, 16));
                Text.append(Character.forDigit(B & 15, 16));
            }
            return DashboardBuild.Sha256.contentEquals(Text);
        } catch (IOException | NoSuchAlgorithmException Invalid) {
            return false;
        }
    }

    Path Find() {
        Set<Path> Locations = new LinkedHashSet<>();
        if (Mod != null && Mod.getParent() != null) Locations.add(Mod.getParent());
        if (Directory.getParent() != null) Locations.add(Directory.getParent());
        // Lunar may expose a relocated code source. Only check the designated
        // 1.8.9 Forge directory in that case, without scanning other profiles.
        String Home = System.getenv("USERPROFILE");
        if (Home != null && !Home.isEmpty()) {
            Locations.add(Paths.get(Home, ".lunarclient", "profiles", "1.8", "mods", "forge-1.8.9"));
        }
        for (Path Location : Locations) {
            Path Exe = Location.resolve(AppName).normalize();
            if (!Exe.isAbsolute() || Exe.toString().startsWith("\\\\")) continue;
            if (Matches(Exe)) return Exe;
        }
        return null;
    }

    private void Warn() {
        if (Warned) return;
        Warned = true;
        System.err.println("[Bedboard:Launch] Could not open the matching Bedboard.exe. Keep it beside the companion JAR or open it manually.");
    }

    boolean TryOpen() {
        Object Play = Claim();
        if (Play == null) return false;
        try {
            if (!Enabled(Directory) || Running(Directory)) return false;
            Path Exe = Find();
            if (Exe == null) {
                Warn();
                return false;
            }
            ProcessBuilder Command = new ProcessBuilder(Exe.toString(), "--from-hypixel");
            Command.directory(Exe.getParent().toFile());
            if (!Current(Play)) return false;
            Process App = Command.start();
            App.getOutputStream().close();
            App.getInputStream().close();
            App.getErrorStream().close();
            return true;
        } catch (IOException | RuntimeException | LinkageError Failure) {
            Warn();
            return false;
        }
    }
}
