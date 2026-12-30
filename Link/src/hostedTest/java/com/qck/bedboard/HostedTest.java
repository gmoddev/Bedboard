package com.qck.bedboard;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.util.Collections;

public final class HostedTest implements SignIn.Transport {
    private static final String Host = "stats.example.invalid";
    private static final String Account = "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa";
    private final SignIn Client = new SignIn(this, Host);
    private String Confirmed;
    private boolean WrongRole;
    private boolean BadChallenge;
    private boolean LoggedOut;

    private static String Code(String Letter) { return String.join("", Collections.nCopies(64, Letter)); }
    private static void Check(boolean Ok) { if (!Ok) throw new AssertionError("Hosted contract failed"); }

    private JsonObject Grant(String Access, String Refresh) {
        JsonObject Response = new JsonObject();
        Response.addProperty("Account", Account);
        Response.addProperty("Client", WrongRole ? "Desktop" : "Link");
        Response.addProperty("Access", Code(Access));
        Response.addProperty("Refresh", Code(Refresh));
        Response.addProperty("ExpiresIn", 900);
        Response.addProperty("SessionRemaining", 86400);
        return Response;
    }

    @Override public JsonObject Post(SignIn.Route Route, JsonObject Request, String Bearer) throws IOException {
        JsonObject Reply = new JsonObject();
        switch (Route) {
            case Challenge:
                Check(Bearer == null && Request.entrySet().size() == 3);
                Check(Request.get("Account").getAsString().equals(Account));
                Check(Request.get("Binding").getAsString().equals(Code("1")));
                Check(Request.get("Name").getAsString().equals("Juniper"));
                Reply.addProperty("Challenge", BadChallenge ? "invalid" : Code("2"));
                Reply.addProperty("ExpiresIn", 60);
                return Reply;
            case Verify:
                Check(Bearer == null && Request.entrySet().size() == 2 && Confirmed != null);
                Check(Request.get("Challenge").getAsString().equals(Code("2")));
                try {
                    Check(Confirmed.equals(Client.ServerId(Account, "Juniper", Code("1"), Code("2"),
                            Request.get("Nonce").getAsString())));
                } catch (Exception Failure) { throw new AssertionError(); }
                Reply.add("Session", Grant("4", "5"));
                Reply.addProperty("Ticket", Code("6"));
                Reply.addProperty("ExpiresIn", 120);
                return Reply;
            case Refresh:
                Check(Bearer.equals(Code("5")) && Request == null);
                return Grant("7", "8");
            case Logout:
                Check(Bearer.equals(Code("8")) && Request == null);
                LoggedOut = true;
                return Reply;
            default: throw new AssertionError();
        }
    }

    private void Run() throws Exception {
        Check(Client.ServerId(Account, "Juniper", Code("1"), Code("2"), Code("3"))
                .equals("7bb48559313cf83270642fc794c271962c228829"));
        SignIn.Result Result = Client.Verify(Account, "Juniper", Code("1"), Id -> Confirmed = Id);
        Check(Result.Ticket.equals(Code("6")) && Result.Link.Account.equals(Account));
        Client.Revoke(Client.Renew(Result.Link));
        Check(LoggedOut);
        WrongRole = true;
        String First = Confirmed;
        try {
            Client.Verify(Account, "Juniper", Code("1"), Id -> Confirmed = Id);
            throw new AssertionError();
        } catch (IOException Expected) { Check(!First.equals(Confirmed)); }
        BadChallenge = true;
        try {
            Client.Verify(Account, "Juniper", Code("1"), Id -> { throw new AssertionError(); });
            throw new AssertionError();
        } catch (IOException Expected) { Check(LoggedOut); }
        try {
            new SignIn(this, "stats.example.invalid/bad");
            throw new AssertionError();
        } catch (IllegalArgumentException Expected) { Check(LoggedOut); }
    }

    public static void main(String[] Args) throws Exception {
        new HostedTest().Run();
        System.out.println("[Bedboard:Test] Verified the Link challenge, client role, rotation and logout contract.");
    }
}
