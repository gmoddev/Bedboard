package com.qck.bedboard;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Main-thread state. The tab list is requested only after a positive in-game signal. */
final class Round {
    static final int Limit = 100;
    private static final Pattern Host = Pattern.compile("(?i)^(?:[a-z0-9-]+\\.)*hypixel\\.net\\.?(?::\\d{1,5})?$");
    private static final Pattern Side = Pattern.compile("(?i)^(?:[RBGYAWPS] +)?(?:red|blue|green|yellow|aqua|white|pink|gr[ae]y)\\s*:");
    private static final Pattern Timer = Pattern.compile("(?i)^(?:Diamond I{2,3}|Emerald I{2,3}|Bed Destruction|Sudden Death|Game End)\\s+in\\s+\\d{1,2}:\\d{2}");
    private static final Pattern Start = Pattern.compile("(?i)^Protect your bed and destroy the enemy beds?\\.$");
    private static final Pattern Finish = Pattern.compile("(?i)^(?:1st Killer\\s*-\\s*[^:<>]+|WINNER!|VICTORY!|GAME OVER!|GAME ENDED!|BED WARS GAME OVER!)$");
    private static final Pattern Pregame = Pattern.compile("(?i)^(?:Waiting\\b|Starting in\\b|Players:\\s*\\d+\\s*/)");
    private static final Pattern Waiting = Pattern.compile("(?i)^(?:Map:|Mode:|Your Level:|Progress:|Level:)");
    private static final Pattern Setting = Pattern.compile("(?i)^(Map|Mode):\\s*([A-Za-z0-9][A-Za-z0-9 '._()&-]{0,31})$");
    private static final Pattern Count = Pattern.compile("(?i)^(Kills|Final Kills|Beds Broken):\\s*(\\d{1,5})$");
    private String MapName = "";
    private String Mode = "";
    private Integer Kills, Finals, Beds;
    private final Map<String, Player> Roster = new LinkedHashMap<>();
    private String Phase = "Idle";
    private String Local = "";
    private long Number;
    private long Sequence;
    private int Missing;
    private int Evidence;
    private boolean Finished;
    private boolean Announced;
    private String LastNotice = "";
    private long LastWhen;
    private boolean Dirty = true;

    // Only map/mode labels and the local sidebar counters can enter a summary.
    static final class Details {
        final String MapName, Mode;
        final Integer Kills, Finals, Beds;
        Details(Round Source) {
            MapName = Source.MapName;
            Mode = Source.Mode;
            Kills = Source.Kills;
            Finals = Source.Finals;
            Beds = Source.Beds;
        }
    }

    static final class Frame {
        final String State;
        final long Match;
        final List<Player> Players;
        final Combat Event;
        final Details Info;
        Frame(String Status, long Id, Collection<Player> Rows, Combat Notice) {
            this(Status, Id, Rows, Notice, null);
        }
        Frame(String Status, long Id, Collection<Player> Rows, Combat Notice, Details Metadata) {
            State = Status;
            Match = Id;
            Players = new ArrayList<>(Rows);
            Event = Notice;
            Info = Metadata;
        }

        Frame WithoutEvent() {
            return Event == null ? this : new Frame(State, Match, Players, null, Info);
        }
    }

    static boolean IsHypixel(String Server) {
        return Server != null && Host.matcher(Server.trim()).matches();
    }

    boolean Active() { return "Playing".equals(Phase); }
    boolean Changed() { return Dirty; }
    Frame Snapshot(Combat Event) {
        Dirty = false;
        return new Frame(Phase, Number, Roster.values(), Event, Active() ? new Details(this) : null);
    }

    private void Stop(String NewPhase, boolean Hold) {
        if (!NewPhase.equals(Phase)) Dirty = true;
        Phase = NewPhase;
        Roster.clear();
        MapName = Mode = "";
        Kills = Finals = Beds = null;
        Local = "";
        Announced = false;
        Evidence = 0;
        LastNotice = "";
        Missing = 0;
        Finished = Hold;
    }

    void Disconnect() { Stop("Idle", false); }

    private void QueueInfo(List<String> Lines) {
        Stop("Waiting", false);
        for (String Row : Lines) {
            if (Row == null || Row.length() > 180 || Row.toLowerCase(Locale.ROOT).contains("\u00a7k")) continue;
            Matcher Item = Setting.matcher(Player.Plain(Row));
            if (!Item.matches()) continue;
            if ("Map".equalsIgnoreCase(Item.group(1))) MapName = Item.group(2);
            else Mode = Item.group(2);
        }
    }

    private void ReadCounts(List<String> Lines) {
        Integer BeforeKills = Kills, BeforeFinals = Finals, BeforeBeds = Beds;
        for (String Row : Lines) {
            Matcher Item = Count.matcher(Player.Plain(Row));
            if (!Item.matches()) continue;
            int Value = Integer.parseInt(Item.group(2));
            if ("Kills".equalsIgnoreCase(Item.group(1))) Kills = Value;
            else if ("Final Kills".equalsIgnoreCase(Item.group(1))) Finals = Value;
            else Beds = Value;
        }
        Dirty |= !java.util.Objects.equals(BeforeKills, Kills) || !java.util.Objects.equals(BeforeFinals, Finals)
                || !java.util.Objects.equals(BeforeBeds, Beds);
    }

    void Announce(String Message) {
        if (Start.matcher(Player.Plain(Message)).matches()) {
            Announced = true;
            Finished = false;
        }
    }

    void Observe(String Self, String Title, List<String> Lines) {
        boolean BedWars = "BEDWARS".equalsIgnoreCase(Player.Plain(Title).replace(" ", ""));
        if (!BedWars || Self == null || !Player.Username.matcher(Self).matches()) {
            if (++Missing >= 8) Stop("Idle", false);
            return;
        }
        int Teams = 0;
        boolean TimerSeen = false;
        boolean Lobby = false;
        for (String Row : Lines) {
            String Text = Player.Plain(Row);
            // A transition can briefly mix old team lines with the next lobby.
            if (Pregame.matcher(Text).find()) {
                QueueInfo(Lines);
                return;
            }
            if (Side.matcher(Text).find()) Teams++;
            if (Timer.matcher(Text).find()) TimerSeen = true;
            if (Waiting.matcher(Text).find()) Lobby = true;
        }
        if (Lobby && Teams < 2 && !TimerSeen) {
            QueueInfo(Lines);
            return;
        }
        if (Finished) return; // A summary can leave the old scoreboard on screen.
        boolean Playing = Teams >= 2 || (Teams >= 1 && TimerSeen) || (Announced && (TimerSeen || Teams > 0));
        if (!Playing) {
            Evidence = 0;
            if (!Active() && !"Waiting".equals(Phase)) {
                Phase = "Waiting";
                Dirty = true;
            }
            if (++Missing >= 12) Stop("Waiting", false);
            return;
        }
        Missing = 0;
        if (!Active() && (++Evidence >= 2 || Announced)) {
            Number++;
            Local = Self;
            Phase = "Playing";
            Dirty = true;
        }
        if (Active()) ReadCounts(Lines);
    }

    void Merge(Collection<Player> Visible) {
        if (!Active() || Missing > 0 || Visible == null) return;
        Map<String, Player> Next = new LinkedHashMap<>();
        for (Player Row : Visible) {
            if (Row == null || Next.size() >= Limit) continue;
            String Key = Row.Key();
            Player Old = Roster.get(Key);
            if (Old != null && Row.Head.isEmpty() && Old.Id.equals(Row.Id)) Row = Row.WithHead(Old.Head);
            // The tab list can keep or briefly restore a spectator after a final.
            if (Old != null && Old.Eliminated && (Old.Id.isEmpty() || Row.Id.isEmpty() || Old.Id.equals(Row.Id))) {
                Row = Row.Eliminate();
            }
            Next.put(Key, Row);
        }
        for (Map.Entry<String, Player> Entry : Roster.entrySet()) {
            if (Entry.getValue().Present && !Next.containsKey(Entry.getKey())) {
                Entry.setValue(Entry.getValue().Left());
                Dirty = true;
            }
        }
        for (Player Row : Next.values()) {
            String Key = Row.Key();
            if (!Roster.containsKey(Key) && Roster.size() >= Limit) continue;
            if (!Row.Same(Roster.get(Key))) {
                Roster.put(Key, Row);
                Dirty = true;
            }
        }
    }

    boolean CanReadTab() { return Active() && Missing == 0; }

    Combat Chat(String Text, long NowMillis) {
        if (Text == null || Text.length() > 512) return null;
        String Plain = Player.Plain(Text);
        if (Start.matcher(Plain).matches()) { Announce(Plain); return null; }
        if (!Active()) return null;
        if (Finish.matcher(Plain).matches()) {
            Stop("Ended", true);
            return null;
        }
        if (!CanReadTab()) return null;
        if (Plain.equals(LastNotice) && NowMillis - LastWhen < 1500L) return null;
        Matcher Line = Combat.Message(Text);
        if (Line == null) return null;
        if (Line.group(3) != null) {
            String Key = Line.group(1).toLowerCase(Locale.ROOT);
            Player Victim = Roster.get(Key);
            if (Victim == null || Victim.Eliminated) return null;
            Roster.put(Key, Victim.Eliminate());
            Dirty = true;
        }
        // Only attributable fights involving us can open tabs or change the clipboard.
        Combat Event = Combat.Attribute(Line, Local, Roster.values(), Sequence + 1);
        if (Event != null) {
            LastNotice = Plain;
            LastWhen = NowMillis;
            Sequence++;
        }
        return Event;
    }
}
