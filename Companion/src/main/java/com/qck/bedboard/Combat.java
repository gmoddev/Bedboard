package com.qck.bedboard;

import java.util.Collection;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** A final victim can be known even when a killer cannot be attributed. */
final class Combat {
    private static final Pattern Notice = Pattern.compile("^([A-Za-z0-9_]{1,16}) (.{3,164})\\.(\\s*FINAL KILL!)?$");
    private static final Pattern Wording = Pattern.compile("(?i)^(?:was|got|were|has|had|fell|slipped|tripped|couldn['\u2019]?t|could not|didn['\u2019]t|did not|howled|caught|played|lost|took|met|went|became|drank|danced|walked|fought|suffered|accepted|ate|felt|ran|saw|thought|tried|learned|found|received|returned|stepped|tasted|made|hit|bit|burned|perished|be|stumbled|forgot|died|could|stood|enjoyed|disconnected)\\b");
    private static final Pattern Credit = Pattern.compile("(?i)\\b(?:by|for|from|to|with|of|against|fighting|meeting|seeing|meet|at|into|avoiding|escaping|while chasing)\\s+([A-Za-z0-9_]{1,16})(?=$|['\u2019]s\\b)");
    private static final Pattern Possessive = Pattern.compile("(?i)\\b([A-Za-z0-9_]{1,16})['\u2019]s\\b");
    private static final Pattern Ambiguous = Pattern.compile("(?i)\\b(?:by|for|from|to|with) [A-Za-z0-9_]{1,16} (?:and|or) [A-Za-z0-9_]{1,16}$");

    final String Kind;
    final String Name;
    final boolean Final;
    final long Seq;

    private Combat(boolean Death, String Opponent, boolean IsFinal, long Sequence) {
        Kind = Death ? "Death" : "Kill";
        Name = Opponent;
        Final = IsFinal;
        Seq = Sequence;
    }

    private static String Known(String Candidate, Collection<Player> Players) {
        for (Player Row : Players) if (Row.Name.equalsIgnoreCase(Candidate)) return Row.Name;
        return null;
    }

    static Matcher Message(String Formatted) {
        if (Formatted == null || Formatted.length() > 512 ||
                Formatted.toLowerCase(Locale.ROOT).contains("\u00a7k")) return null;
        String Text = Player.Plain(Formatted);
        if (Text.indexOf(':') >= 0 || Text.indexOf('>') >= 0 || Text.indexOf('<') >= 0) return null;
        Matcher Line = Notice.matcher(Text);
        return Line.matches() && Wording.matcher(Line.group(2)).find() ? Line : null;
    }

    static Combat Parse(String Formatted, String Local, Collection<Player> Players, long Sequence) {
        return Attribute(Message(Formatted), Local, Players, Sequence);
    }

    static Combat Attribute(Matcher Line, String Local, Collection<Player> Players, long Sequence) {
        if (Local == null || Line == null || Ambiguous.matcher(Line.group(2)).find()) return null;
        String Victim = Known(Line.group(1), Players);
        if (Victim == null) return null;
        String Killer = null;
        for (Pattern Clue : new Pattern[]{Credit, Possessive}) {
            Matcher Match = Clue.matcher(Line.group(2));
            while (Match.find()) {
                String Found = Known(Match.group(1), Players);
                if (Found == null) continue;
                if (Killer != null && !Found.equals(Killer)) return null;
                Killer = Found;
            }
        }
        if (Killer == null || Killer.equalsIgnoreCase(Victim)) return null;
        boolean Death = Local.equalsIgnoreCase(Victim);
        if (!Death && !Local.equalsIgnoreCase(Killer)) return null;
        return new Combat(Death, Death ? Killer : Victim, Line.group(3) != null, Sequence);
    }
}
