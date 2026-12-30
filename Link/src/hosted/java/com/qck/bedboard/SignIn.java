package com.qck.bedboard;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.concurrent.TimeUnit;

/** Only Minecraft handles its own authentication. Bedboard receives a one-use proof. */
final class SignIn {
    enum Route {
        Challenge("challenge"), Verify("verify"), Refresh("refresh"), Logout("logout");
        final String Path;
        Route(String Path) { this.Path = Path; }
    }

    interface Transport {
        JsonObject Post(Route Route, JsonObject Request, String Bearer) throws IOException;
    }

    interface Approval {
        void Confirm(String ServerId) throws Exception;
    }

    static final class Grant {
        final String Account;
        final String Access;
        final String Refresh;
        final long RenewAt;
        final long End;

        Grant(JsonObject Data, String Expected) throws IOException {
            Account = Data.get("Account").getAsString();
            Access = Data.get("Access").getAsString();
            Refresh = Data.get("Refresh").getAsString();
            int Life = Data.get("ExpiresIn").getAsInt();
            int Remaining = Data.get("SessionRemaining").getAsInt();
            if (!Account.equals(Expected) || !"Link".equals(Data.get("Client").getAsString())
                    || !Code(Access) || !Code(Refresh) || Access.equals(Refresh)
                    || Life < 1 || Life > 900 || Remaining < Life || Remaining > 86400) throw new IOException();
            long Now = System.nanoTime();
            End = Now + TimeUnit.SECONDS.toNanos(Remaining);
            RenewAt = Remaining <= Life ? End : Now + TimeUnit.SECONDS.toNanos(Math.max(1, Life - 45));
        }
    }

    static final class Result {
        final Grant Link;
        final String Ticket;
        Result(Grant Link, String Ticket) { this.Link = Link; this.Ticket = Ticket; }
    }

    private final Transport Service;
    private final String Host;
    SignIn(Transport Service, String Host) {
        if (Host.length() > 253 || !Host.matches("(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\\.)+[a-z]{2,63}"))
            throw new IllegalArgumentException("Expected a DNS name");
        this.Service = Service;
        this.Host = Host;
    }

    private static boolean Code(String Value) { return Value.matches("[0-9a-f]{64}"); }

    private static String Hex(byte[] Bytes) {
        StringBuilder Text = new StringBuilder(Bytes.length * 2);
        for (byte B : Bytes) {
            Text.append(Character.forDigit(B >> 4 & 15, 16));
            Text.append(Character.forDigit(B & 15, 16));
        }
        return Text.toString();
    }

    String ServerId(String Account, String Name, String Binding, String Challenge, String Nonce) throws Exception {
        String Text = "Bedboard v1\n" + Host + "\n" + Account + "\n" + Name + "\n" + Binding + "\n" + Challenge + "\n" + Nonce;
        return "7" + Hex(MessageDigest.getInstance("SHA-256").digest(Text.getBytes(StandardCharsets.UTF_8))).substring(0, 39);
    }

    Result Verify(String Account, String Name, String Binding, Approval Local) throws Exception {
        if (!Account.matches("[a-f0-9]{32}") || Account.matches("0{32}")
                || !Name.matches("[a-zA-Z0-9_]{1,16}") || !Code(Binding)) throw new IOException();
        JsonObject Start = new JsonObject();
        Start.addProperty("Name", Name);
        Start.addProperty("Account", Account);
        Start.addProperty("Binding", Binding);
        JsonObject Pending = Service.Post(Route.Challenge, Start, null);
        String Challenge = Pending.get("Challenge").getAsString();
        if (!Code(Challenge) || Pending.get("ExpiresIn").getAsInt() != 60) throw new IOException();
        // The service cannot supply an arbitrary server login hash. Include fresh local randomness.
        byte[] Bytes = new byte[32];
        new SecureRandom().nextBytes(Bytes);
        String Nonce = Hex(Bytes);
        Local.Confirm(ServerId(Account, Name, Binding, Challenge, Nonce));
        JsonObject Proof = new JsonObject();
        Proof.addProperty("Challenge", Challenge);
        Proof.addProperty("Nonce", Nonce);
        JsonObject Reply = Service.Post(Route.Verify, Proof, null);
        String Ticket = Reply.get("Ticket").getAsString();
        if (!Code(Ticket) || Reply.get("ExpiresIn").getAsInt() != 120) throw new IOException();
        return new Result(new Grant(Reply.getAsJsonObject("Session"), Account), Ticket);
    }

    Grant Renew(Grant Old) throws IOException {
        Grant Next = new Grant(Service.Post(Route.Refresh, null, Old.Refresh), Old.Account);
        if (Old.Refresh.equals(Next.Refresh) || Old.Access.equals(Next.Access)) throw new IOException();
        return Next;
    }

    void Revoke(Grant Grant) {
        try {
            Service.Post(Route.Logout, null, Grant.Refresh);
        } catch (IOException | RuntimeException Ignored) {
            // Local sign-out always completes. Server grants also have an absolute lifetime.
        }
    }
}
