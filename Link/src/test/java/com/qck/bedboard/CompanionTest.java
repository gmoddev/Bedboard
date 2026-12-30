package com.qck.bedboard;

import com.google.gson.Gson;
import java.awt.image.BufferedImage;
import java.io.BufferedReader;
import java.io.File;
import java.io.InputStreamReader;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.UUID;
import net.minecraft.scoreboard.ScorePlayerTeam;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraftforge.client.event.ClientChatReceivedEvent;
import net.minecraftforge.fml.client.FMLClientHandler;
import net.minecraftforge.fml.common.FMLCommonHandler;
import net.minecraftforge.fml.common.Loader;
import net.minecraftforge.fml.common.Mod;
import net.minecraftforge.fml.common.ModContainer;
import net.minecraftforge.fml.common.discovery.ASMDataTable;
import net.minecraftforge.fml.common.discovery.ContainerType;
import net.minecraftforge.fml.common.discovery.ModCandidate;
import net.minecraftforge.fml.common.eventhandler.SubscribeEvent;
import net.minecraftforge.fml.common.gameevent.TickEvent;
import net.minecraftforge.fml.relauncher.FMLRelaunchLog;
import net.minecraftforge.fml.relauncher.Side;

public final class CompanionTest {
    private static int Checks;
    private static final Player Self = new Player("CloudJune", "11111111111141118111111111111111", "Blue", "", true, true);
    private static final Player Other = new Player("Inkblot", "22222222222242228222222222222222", "Red", "", true, false);
    private static final Player Third = new Player("FrostTea", "33333333333343338333333333333333", "White", "", true, false);
    private static final List<String> Active = Arrays.asList("Diamond II in 5:57", "R Red: \u2714", "B Blue: \u2714 YOU");
    private static final List<String> Pregame = Arrays.asList("Map: Lighthouse", "Players: 14/16", "Starting in 1s", "Mode: Doubles");
    private static final String Death = "\u00a79CloudJune\u00a77 was killed by \u00a7cInkblot\u00a77. \u00a7b\u00a7lFINAL KILL!";
    private static final String Kill = "Inkblot was knocked into the void by CloudJune.";

    private static void Check(boolean Good, String Description) {
        if (!Good) throw new AssertionError(Description);
        Checks++;
    }

    private static void Discover() throws Exception {
        java.lang.reflect.Field LogSide = FMLRelaunchLog.class.getDeclaredField("side");
        LogSide.setAccessible(true);
        LogSide.set(null, Side.CLIENT);
        File Jar = new File(System.getProperty("java.class.path").split(File.pathSeparator)[1]);
        Check(Jar.isFile(), "Tests must load the packaged JAR");
        ModCandidate Candidate = new ModCandidate(Jar, Jar, ContainerType.JAR);
        java.io.PrintStream Out = System.out;
        java.io.PrintStream Err = System.err;
        try {
            net.minecraftforge.fml.common.FMLLog.fine("Scanning the test JAR");
        } finally {
            System.setOut(Out);
            System.setErr(Err);
        }
        Loader.injectData("11", "15", "1", "2318", "1.8.9", "stable_22", new File("."), new ArrayList<String>());
        java.lang.reflect.Field Delegate = FMLCommonHandler.class.getDeclaredField("sidedDelegate");
        Delegate.setAccessible(true);
        Delegate.set(FMLCommonHandler.instance(), FMLClientHandler.instance());
        List<ModContainer> Mods = Candidate.explore(new ASMDataTable());
        Check(Mods.size() == 1, "One Forge mod");
        ModContainer Found = Mods.get(0);
        Check("bedboardlink".equals(Found.getModId()) && "Bedboard Link".equals(Found.getName()), "Discovery");
        Check("2.0.0-alpha.1".equals(Found.getVersion()), "Version");
        Check(BedboardLink.class.getMethod("Locate", net.minecraftforge.fml.common.event.FMLPreInitializationEvent.class)
                .isAnnotationPresent(Mod.EventHandler.class), "Forge supplies the mod location");
        Mod Meta = BedboardLink.class.getAnnotation(Mod.class);
        Check(Meta.clientSideOnly() && "[1.8.9]".equals(Meta.acceptedMinecraftVersions())
                && "*".equals(Meta.acceptableRemoteVersions()), "Client only");
        Check(BedboardLink.class.getMethod("OnTick", TickEvent.ClientTickEvent.class).isAnnotationPresent(SubscribeEvent.class), "Tick");
        Check(BedboardLink.class.getMethod("OnChat", ClientChatReceivedEvent.class).isAnnotationPresent(SubscribeEvent.class), "Chat");
        Check(BedboardLink.class.getMethod("Initialize", net.minecraftforge.fml.common.event.FMLInitializationEvent.class)
                .isAnnotationPresent(Mod.EventHandler.class), "Init");
        Scoreboard Board = new Scoreboard();
        ScorePlayerTeam Team = Board.func_96527_f("Sample");
        Team.func_96666_b("\u00a7cR \u00a7c");
        String Label = ScorePlayerTeam.func_96667_a(Team, Other.Name);
        Check(Player.Visible(Label, Other.Name, UUID.randomUUID(), Self.Name, false).Team.equals("Red"), "Vanilla team formatting");
        System.out.println("[Bedboard:Test] Forge discovered the packaged 1.8.9 mod.");
    }

    private static Round Playing() {
        Round Game = new Round();
        Game.Observe(Self.Name, "BED WARS", Active);
        Check(!Game.CanReadTab(), "Require stable evidence");
        Game.Observe(Self.Name, "\u00a7e\u00a7lBED WARS", Active);
        Check(Game.CanReadTab(), "Live match");
        Game.Merge(Arrays.asList(Self, Other));
        return Game;
    }

    private static void Phases() {
        for (String S : new String[]{"hypixel.net", "mc.hypixel.net:25565", "US.MC.HYPIXEL.NET."})
            Check(Round.IsHypixel(S), "Valid server");
        for (String S : new String[]{"hypixel.net.example", "nothypixel.net", "localhost", "mc.hypixel.net:xx", null})
            Check(!Round.IsHypixel(S), "Server scope");
        Round Game = new Round();
        Game.Observe(Self.Name, "SKYWARS", Active);
        Game.Merge(Arrays.asList(Self, Other));
        Check(Game.Snapshot(null).Players.isEmpty(), "No other games");
        for (int I = 0; I < 20; I++) {
            Game.Observe(Self.Name, "BED WARS", Pregame);
            Game.Merge(Arrays.asList(Self, Other));
            Check(Game.Snapshot(null).Players.isEmpty() && !Game.CanReadTab(), "No lobby capture");
        }
        for (String Noun : new String[]{"bed", "beds"}) {
            Game.Chat("Protect your bed and destroy the enemy " + Noun + ".", 1000L);
            Game.Observe(Self.Name, "BED WARS", Active);
            Check(Game.CanReadTab(), "Start signal");
            Game.Merge(Arrays.asList(Self, Other));
            Check(Game.Snapshot(null).Players.size() == 2, "Post-start players");
            Game.Merge(Arrays.asList(Other, Third, Self, Third));
            Check(Game.Snapshot(null).Players.size() == 3, "Late join and stable deduplication");
            Game.Merge(Arrays.asList(Self, Third));
            Check(!Game.Snapshot(null).Players.get(1).Present, "Retain departed opponent for attribution");
            Combat Event = Game.Chat(Death, 2000L);
            Check(Event != null && Event.Final && "Death".equals(Event.Kind), "Death after disappearance");
            Check(Game.Chat(Death, 2200L) == null, "No duplicate");
            Game.Merge(Arrays.asList(Self, Other));
            Check(Game.Snapshot(null).Players.get(1).Present, "Rejoin");
            Check("Kill".equals(Game.Chat(Kill, 3100L).Kind), "Kill");
            Game.Observe(Self.Name, "", Collections.<String>emptyList());
            Check(Game.Active() && !Game.CanReadTab(), "Temporary scoreboard loss");
            Check(Game.Chat(Death, 4100L) == null, "No attribution while the scoreboard is missing");
            Game.Observe(Self.Name, "BED WARS", Active);
            Game.Chat("1st Killer - FrostTea - 7", 4200L);
            Check("Ended".equals(Game.Snapshot(null).State) && !Game.Active(), "Summary");
            for (int I = 0; I < 5; I++) Game.Observe(Self.Name, "BED WARS", Active);
            Check(!Game.Active(), "No reopen on old sidebar");
            Game.Observe(Self.Name, "BED WARS", Pregame);
        }
        Game = Playing();
        List<String> Mixed = new ArrayList<>(Active);
        Mixed.add("Starting in 2s");
        Game.Observe(Self.Name, "BED WARS", Mixed);
        Game.Observe(Self.Name, "BED WARS", Mixed);
        Check(!Game.CanReadTab() && Game.Snapshot(null).Players.isEmpty(), "Actual countdown beats stale playing evidence");
        Game.Chat("Protect your bed and destroy the enemy beds.", 4200L);
        Game.Observe(Self.Name, "BED WARS", Collections.singletonList("Players: 16/16"));
        Check(!Game.CanReadTab(), "Announcement is insufficient when still in the lobby");
        Game = Playing();
        Game.Observe(Self.Name, "BED WARS", Pregame);
        Check(!Game.Active() && Game.Snapshot(null).Players.isEmpty(), "Direct requeue");
        Game = Playing();
        Game.Disconnect();
        Check(Game.Chat(Death, 14000) == null && Game.Snapshot(null).Players.isEmpty(), "Disconnect");
    }

    private static void GameDetails() {
        Round Game = new Round();
        Game.Observe(Self.Name, "BED WARS", Arrays.asList("Players: 12/16", "\u00a7fMap: \u00a7bLighthouse", "Mode: Doubles"));
        Check(Game.Snapshot(null).Info == null, "No waiting-room details leave the game");
        Game.Announce("Protect your bed and destroy the enemy beds.");
        List<String> Sidebar = new ArrayList<>(Active);
        Sidebar.addAll(Arrays.asList("Kills: 5", "\u00a77Final Kills: \u00a7b2", "Beds Broken: 1"));
        Game.Observe(Self.Name,"BED WARS",Sidebar);
        Round.Frame First = Game.Snapshot(null);
        Check(First.Info.MapName.equals("Lighthouse") && First.Info.Mode.equals("Doubles"), "Map and mode survive start");
        Check(First.Info.Kills==5 && First.Info.Finals==2 && First.Info.Beds==1, "Read local scoreboard totals");
        Game.Observe(Self.Name, "BED WARS", Sidebar);
        Check(!Game.Changed(),"Repeated scoreboard is quiet");
        Sidebar.set(Sidebar.size()-1,"Beds Broken: 2");
        Game.Observe(Self.Name, "BED WARS", Sidebar);
        Check(Game.Changed() && Game.Snapshot(null).Info.Beds==2 && First.Info.Beds==1,"Totals are independent snapshots");
        Game.Observe(Self.Name, "BED WARS", Active);
        Check(Game.Snapshot(null).Info.Finals==2,"Keep last observed counter on a partial sidebar");
        Game.Observe(Self.Name, "BED WARS", Arrays.asList("Starting in 5s","Map: \u00a7kMasked","Mode: invalid <tag>"));
        Game.Observe(Self.Name, "BED WARS", Active);
        Game.Observe(Self.Name, "BED WARS", Active);
        Round.Details Second=Game.Snapshot(null).Info;
        Check(Second.MapName.isEmpty() && Second.Mode.isEmpty() && Second.Kills==null && Second.Beds==null,
                "New game resets labels and private or malformed rows are excluded");
        Game.Disconnect();
        Check(Game.Snapshot(null).Info==null,"No data after disconnect");
    }

    private static void Finals() {
        Round Game = Playing();
        Game.Merge(Arrays.asList(Self, Other, Third));
        Round.Frame Original = Game.Snapshot(null);
        for (String Text : new String[]{
                "Inkblot was killed by FrostTea.", "Inkblot disconnected.", "Inkblot fell into the void.",
                "Inkblot: FrostTea was killed by CloudJune. FINAL KILL!", "Inkblot was killed by FrostTea. FINAL KILL! hi",
                "\u00a7kInkblot\u00a7r was killed by FrostTea. FINAL KILL!", "Stranger was killed by FrostTea. FINAL KILL!",
                "BED DESTRUCTION > Inkblot was killed by FrostTea. FINAL KILL!"}) {
            Check(Game.Chat(Text, 2000) == null && !Game.Changed(), "Ignore non-final or unrelated text");
        }
        Game.Merge(Arrays.asList(Self, Third));
        Check(!Game.Snapshot(null).Players.get(1).Eliminated, "A tab disappearance alone is not a final");
        String ThirdParty = "\u00a7cInkblot\u00a77 was knocked into the void by FrostTea. \u00a7b\u00a7lFINAL KILL!";
        Check(Game.Chat(ThirdParty, 3100) == null && Game.Changed(), "Third-party final changes roster only");
        Round.Frame Final = Game.Snapshot(null);
        Check(Final.Players.get(1).Eliminated && !Final.Players.get(1).Present && !Final.Players.get(2).Eliminated,
                "Only the victim is out, even after leaving tab");
        Check(!Original.Players.get(1).Eliminated, "Previous snapshot is immutable");
        Game.Merge(Arrays.asList(Self, Other, Third));
        Check(Game.Snapshot(null).Players.get(1).Eliminated, "Tab refresh cannot undo a final");
        Game.Merge(Arrays.asList(Self, Other, Third));
        Check(!Game.Changed(), "Stable frame after a final");
        Check(Game.Chat(ThirdParty, 6000) == null && !Game.Changed(), "Duplicate final is idempotent");
        Check(Game.Chat("FrostTea fell into the void. FINAL KILL!", 6400) == null &&
                Game.Snapshot(null).Players.get(2).Eliminated, "Unattributed final, no invented combat event");
        Check(Game.Chat(Death, 7700) != null && Game.Snapshot(null).Players.get(0).Eliminated, "Local final death");
        Game.Observe(Self.Name, "BED WARS", Pregame);
        Game.Observe(Self.Name, "BED WARS", Active);
        Game.Observe(Self.Name, "BED WARS", Active);
        Game.Merge(Arrays.asList(Self, Other));
        for (Player Row : Game.Snapshot(null).Players) Check(!Row.Eliminated, "Next match resets finals");
        Check("Kill".equals(Game.Chat(Kill, 8500).Kind) && !Game.Snapshot(null).Players.get(1).Eliminated,
                "Respawnable local kill");
        Check(Game.Chat(Kill + " FINAL KILL!", 8800).Final && Game.Snapshot(null).Players.get(1).Eliminated,
                "Local final kill still triggers the opponent action");
        Check(Game.Chat(Kill + " FINAL KILL!", 12000) == null && !Game.Changed(), "No second final action");
    }

    private static void Notices() {
        List<Player> Players = Arrays.asList(Self, Other, Third);
        Player NamedKilled = new Player("killed", "", "Red", "", true, false);
        Check(Combat.Parse("CloudJune was killed.", Self.Name, Arrays.asList(Self, NamedKilled), 1) == null,
                "A verb alone cannot identify a player");
        for (String Template : new String[]{"was killed by X", "was knocked into the void by X", "was X's final #123",
                "got rekt by X", "took the L to X", "was glazed in BBQ sauce by X", "was struck down by X",
                "was hit off by a love bomb from X", "was banished into the ether by X's holiday spirit",
                "died in close combat to X", "be sent to Davy Jones' locker by X", "was X's #1,234 final kill",
                "was killed by X's Golem", "was no match for X", "howled into the void for X", "danced to X's tune",
                "stumbled on a trap set by X", "forgot how many blocks they had left while fighting X"}) {
            Combat Lost = Combat.Parse("CloudJune " + Template.replace("X", "Inkblot") + ". FINAL KILL!", Self.Name, Players, 1);
            Combat Won = Combat.Parse("Inkblot " + Template.replace("X", "CloudJune") + ".", Self.Name, Players, 2);
            Check(Lost != null && Lost.Name.equals("Inkblot") && "Death".equals(Lost.Kind) && Lost.Final, Template);
            Check(Won != null && Won.Name.equals("Inkblot") && "Kill".equals(Won.Kind) && !Won.Final, Template);
        }
        for (String Text : new String[]{"CloudJune fell into the void.", "CloudJune died.", "CloudJune was killed by Unknown.",
                "Inkblot was killed by FrostTea.", "CloudJune was killed by Inkblot and FrostTea.",
                "CloudJune was killed by CloudJune.", "CloudJune was killed by Inkblot: lol.", "[MVP+] " + Death,
                "CloudJune was killed by \u00a7kInkblot.", "CloudJune joined (3/16) Inkblot.",
                "CloudJune: was killed by Inkblot.", "BED DESTRUCTION > Red Bed was destroyed by CloudJune!"})
            Check(Combat.Parse(Text, Self.Name, Players, 3) == null, "Reject: " + Text);
    }

    private static void Visibility() {
        UUID Id = UUID.randomUUID();
        Check(Player.Visible("§c§lR §r§cInkblot§r", "Inkblot", Id, Self.Name, false).Id.length() == 32, "Visible");
        Check(Player.Visible("§cR Alias", "OtherName", Id, Self.Name, false).Id.isEmpty(), "No underlying identifier");
        Check(Player.Visible("§cR Alias", "OtherName", Id, Self.Name, false).Name.equals("Alias"), "Keep visible name");
        Check(Player.Visible("§7S FrostTea", "FrostTea", Id, Self.Name, false).Team.equals("Gray"), "Gray team");
        Check(Player.Visible("Inkblot", "Inkblot", Id, Self.Name, false).Name.equals("Inkblot"), "Visible without colors");
        Check(Player.Visible("§cR [VIP] Inkblot", "Inkblot", Id, Self.Name, false).Team.equals("Red"), "Team before rank");
        Check(Player.Visible("[77✫] §9B Inkblot", "Inkblot", Id, Self.Name, false).Team.equals("Blue"), "Team after level");
        for (String S : new String[]{"§c§kScrambled", "???", "§cR ********", "§cR ../user", "", null})
            Check(Player.Visible(S, "Invisible", Id, Self.Name, false) == null, "Hidden text");
        Check(Player.Visible("§cInkblot", "Inkblot", Id, Self.Name, true) == null, "Spectator");
        BufferedImage Skin = new BufferedImage(64, 32, BufferedImage.TYPE_INT_ARGB);
        Skin.setRGB(8, 8, 0xFF80CC44);
        Skin.setRGB(9, 8, 0xFF101010);
        Skin.setRGB(41, 8, 0xFFFF0088);
        Skin.setRGB(42, 8, 0x80FFFFFF);
        Check(Faces.Crop(Skin).length() == 384 && Faces.Crop(Skin).startsWith("80cc44ff0088808080"), "Face and hat composite");
        Check(Faces.Crop(null).isEmpty() && Faces.Crop(new BufferedImage(5, 8, 2)).isEmpty(), "Fallback");
    }

    private static void Startup() throws Exception {
        Path Data = Files.createTempDirectory("Bedboard-Launch-");
        Path Settings = Data.resolve("Settings.json");
        Path Lock = Data.resolve("Running.lock");
        Path Wrong = Data.resolve("Bedboard.exe");
        try {
            Launch Start = new Launch(Data, null);
            Object First = new Object();
            Object Second = new Object();
            Check(Start.Claim() == null, "No startup before joining");
            Start.Observe(First, false);
            Check(Start.Claim() == First, "Open on first connection without a dashboard");
            for (int I = 0; I < 20; I++) {
                Start.Observe(First, false);
                Check(Start.Claim() == null, "Polling ticks do not repeat startup");
            }
            Start.Observe(null, false);
            Start.Observe(First, false);
            Check(Start.Claim() == null, "A world transition is still the same connection");
            Start.Observe(Second, false);
            Check(Start.Claim() == Second, "Opening is rearmed on a new connection");
            Start.Observe(First, true);
            Start.Observe(First, false);
            Check(Start.Claim() == null, "Reusing an open app respects a subsequent manual exit");
            Start.Observe(Second, false);
            Start.Paired();
            Check(Start.Claim() == null, "Pairing before the launch attempt consumes it");
            Start.Observe(First, false);
            Start.Observe(null, false);
            Check(Start.Claim() == null, "Cancelled join cannot launch a stale app");
            Check(Launch.Enabled(Data), "First run defaults on");
            Files.write(Settings, "{\"Version\":1,\"OnDeath\":2}".getBytes(StandardCharsets.UTF_8));
            Check(Launch.Enabled(Data), "Existing settings default on");
            Files.write(Settings, "{\"Version\":1,\"AutoLaunch\":1}".getBytes(StandardCharsets.UTF_8));
            Check(Launch.Enabled(Data), "Explicitly on");
            for (String Invalid : new String[]{"", "bad", "{}", "{\"Version\":1,\"AutoLaunch\":0}",
                    "{\"Version\":1,\"AutoLaunch\":\"1\"}", "{\"Version\":2,\"AutoLaunch\":1}",
                    "{\"Version\":1,\"AutoLaunch\":42}"}) {
                Files.write(Settings, Invalid.getBytes(StandardCharsets.UTF_8));
                Check(!Launch.Enabled(Data), "Disabled or invalid settings fail closed");
            }
            Files.write(Settings, new byte[8193]);
            Check(!Launch.Enabled(Data), "Oversized settings fail closed");
            Check(!Launch.Running(Data), "An absent lock allows startup");
            try (java.io.RandomAccessFile Owner = new java.io.RandomAccessFile(Lock.toFile(), "rw");
                    java.nio.channels.FileLock Held = Owner.getChannel().lock()) {
                Check(Held.isValid() && Launch.Running(Data), "Do not duplicate a running app");
            }
            Check(!Launch.Running(Data), "A stale file is not a live lock");
            Check(!Launch.Matches(Wrong), "Missing image");
            Files.write(Wrong, new byte[]{77, 90});
            Check(!Launch.Matches(Wrong), "Reject unrelated executables");
            Path Real = new File("Bedboard.exe").toPath().toAbsolutePath();
            Check(Launch.Matches(Real), "Expected paired EXE");
            byte[] Changed = Files.readAllBytes(Real);
            Changed[100] ^= 1;
            Files.write(Wrong, Changed);
            Check(!Launch.Matches(Wrong), "Reject a changed EXE of the same size");
            Launch Beside = new Launch(Data, Real.resolveSibling("BedboardLink.jar"));
            Check(Real.equals(Beside.Find()), "Prefer the app beside the companion");
        } finally {
            Files.deleteIfExists(Wrong);
            Files.deleteIfExists(Lock);
            Files.deleteIfExists(Settings);
            Files.deleteIfExists(Data);
        }
    }

    private static void Transport() throws Exception {
        Path Directory = Files.createTempDirectory("Bedboard-IPC-");
        String Nonce = UUID.randomUUID().toString().replace("-", "");
        try (ServerSocket Server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            Server.setSoTimeout(5000);
            Files.write(Directory.resolve("Link.txt"), (Server.getLocalPort() + " " + Nonce).getBytes(StandardCharsets.US_ASCII));
            Round Game = Playing();
            Link Connection = new Link(Directory);
            Connection.Publish(Game.Snapshot(Game.Chat(Death, 2000)));
            Thread Worker = Connection.Start();
            try (Socket Peer = Server.accept()) {
                Peer.setSoTimeout(4000);
                BufferedReader Input = new BufferedReader(new InputStreamReader(Peer.getInputStream(), StandardCharsets.UTF_8));
                Check(Input.readLine().equals("Bedboard/1 " + Nonce), "Pairing");
                Peer.getOutputStream().write('1');
                String Fresh = Input.readLine();
                Check(Fresh.contains("Inkblot") && Fresh.contains("Playing") && !Fresh.contains("Death"), "No stale action on reconnect");
                Peer.getOutputStream().write('1');
                Connection.Publish(Game.Snapshot(Game.Chat(Kill, 3100)));
                String Message = Input.readLine();
                Check(Message.contains("\"Kind\":\"Kill\"") && !Message.contains("knocked") && !Message.contains("hypixel"), "Event only");
                Peer.getOutputStream().write('1');
                Check(Input.readLine().equals("."), "No repeated roster while idle");
                Peer.getOutputStream().write('1');
            } finally {
                Worker.interrupt();
                Worker.join(3500);
            }
            Check(!Worker.isAlive(), "Transport closes");
        } finally {
            Files.deleteIfExists(Directory.resolve("Link.txt"));
            Files.deleteIfExists(Directory);
        }
    }

    public static void main(String[] Args) throws Exception {
        Discover();
        Phases();
        GameDetails();
        Finals();
        Notices();
        Visibility();
        Startup();
        Transport();
        Round Match = Playing();
        Files.write(new File("ExampleFrame.json").toPath(), new Gson().toJson(Match.Snapshot(Match.Chat(Death, 1000))).getBytes(StandardCharsets.UTF_8));
        System.out.println("[Bedboard:Test] " + Checks + " checks passed.");
    }
}
