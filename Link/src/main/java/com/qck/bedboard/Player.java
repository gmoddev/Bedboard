package com.qck.bedboard;

import java.util.Locale;
import java.util.UUID;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Immutable visible tab row. Never send an underlying name when an override is present. */
final class Player {
    static final Pattern Username = Pattern.compile("[A-Za-z0-9_]{1,16}");
    private static final Pattern Formatting = Pattern.compile("(?i)\\u00a7[0-9a-fk-or]");
    private static final Pattern Color = Pattern.compile("(?i)\\u00a7([0-9a-f])");
    private static final String Tags = "(?:\\[[^\\]]{1,24}\\]\\s*){0,3}";
    private static final Pattern Prefix = Pattern.compile("(?i)^" + Tags
            + "(?:([RBGYAWPS])\\s+)?" + Tags + "([A-Za-z0-9_]{1,16})$");
    private static final Pattern Hidden = Pattern.compile("(?i)\\u00a7k|\\?{2,}|\\*{2,}");
    final String Name;
    final String Id;
    final String Team;
    final String Head;
    final boolean Present;
    final boolean You;
    final boolean Eliminated;

    Player(String Label, String PublicId, String Side, String Pixels, boolean InTab, boolean Local) {
        this(Label, PublicId, Side, Pixels, InTab, Local, false);
    }

    private Player(String Label, String PublicId, String Side, String Pixels, boolean InTab, boolean Local, boolean Out) {
        Name = Label;
        Id = PublicId;
        Team = Side;
        Head = Pixels;
        Present = InTab;
        You = Local;
        Eliminated = Out;
    }

    static String Plain(String Text) {
        return Text == null ? "" : Formatting.matcher(Text).replaceAll("").trim();
    }

    static String Side(String Formatted, String Letter) {
        Matcher Match = Color.matcher(Formatted);
        String Last = "";
        while (Match.find()) Last = Match.group(1).toLowerCase(Locale.ROOT);
        if (Letter != null) {
            switch (Letter.toUpperCase(Locale.ROOT)) {
                case "R": return "Red";
                case "B": return "Blue";
                case "G": return "7".equals(Last) || "8".equals(Last) ? "Gray" : "Green";
                case "Y": return "Yellow";
                case "A": return "Aqua";
                case "W": return "White";
                case "P": return "Pink";
                case "S": return "Gray";
                default: break;
            }
        }
        switch (Last) {
            case "4": case "c": return "Red";
            case "1": case "9": return "Blue";
            case "2": case "a": return "Green";
            case "e": return "Yellow";
            case "b": case "3": return "Aqua";
            case "f": return "White";
            case "d": return "Pink";
            case "7": case "8": return "Gray";
            default: return "";
        }
    }

    static Player Visible(String Tab, String Profile, UUID ProfileId, String Self, boolean Spectator) {
        if (Spectator || Tab == null || Tab.length() > 180 || Hidden.matcher(Tab).find()) return null;
        Matcher Display = Prefix.matcher(Plain(Tab));
        if (!Display.matches()) return null;
        String Visible = Display.group(2);
        // Some client mods strip all formatting from a visible row. A plain
        // matching name is still useful after a confirmed game start.
        String Team = Side(Tab.substring(0, Math.max(0, Tab.lastIndexOf(Visible))), Display.group(1));
        if (Team.isEmpty() && !Visible.equalsIgnoreCase(Profile)) return null;
        String Id = Visible.equalsIgnoreCase(Profile) && ProfileId != null
                ? ProfileId.toString().replace("-", "") : "";
        return new Player(Visible, Id, Team, "", true, Visible.equalsIgnoreCase(Self));
    }

    Player WithHead(String Pixels) { return new Player(Name, Id, Team, Pixels, Present, You, Eliminated); }
    Player Left() { return new Player(Name, Id, Team, Head, false, You, Eliminated); }
    Player Eliminate() { return new Player(Name, Id, Team, Head, Present, You, true); }
    String Key() { return Name.toLowerCase(Locale.ROOT); }
    boolean Same(Player Other) {
        return Other != null && Other.Name.equals(Name) && Other.Id.equals(Id) && Other.Team.equals(Team)
                && Other.Head.equals(Head) && Other.Present == Present && Other.You == You
                && Other.Eliminated == Eliminated;
    }
}
