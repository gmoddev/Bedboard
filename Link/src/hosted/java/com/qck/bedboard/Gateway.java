package com.qck.bedboard;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.TimeUnit;
import javax.net.ssl.HttpsURLConnection;

/** A single build-time origin. No credentials, errors or response bodies are logged. */
final class Gateway implements SignIn.Transport {
    @Override public JsonObject Post(SignIn.Route Route, JsonObject Request, String Bearer) throws IOException {
        URL Url = new URL("https", DashboardBuild.Host, 443, "/v1/auth/" + Route.Path);
        HttpsURLConnection Http = (HttpsURLConnection) Url.openConnection(Proxy.NO_PROXY);
        return Submit(Http, Route, Request, Bearer);
    }

    static JsonObject Submit(HttpURLConnection Http, SignIn.Route Route, JsonObject Request, String Bearer) throws IOException {
        Http.setInstanceFollowRedirects(false);
        Http.setUseCaches(false);
        Http.setAllowUserInteraction(false);
        Http.setConnectTimeout(3500);
        Http.setReadTimeout(7500);
        Http.setRequestMethod("POST");
        Http.setRequestProperty("Accept", "application/json");
        Http.setRequestProperty("Cache-Control", "no-store");
        if (Bearer != null) Http.setRequestProperty("Authorization", "Bearer " + Bearer);
        byte[] Body = Request == null ? new byte[0] : Request.toString().getBytes(StandardCharsets.UTF_8);
        long Deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(12);
        try {
            Http.setDoOutput(true);
            if (Request != null) Http.setRequestProperty("Content-Type", "application/json");
            Http.setFixedLengthStreamingMode(Body.length);
            try (OutputStream Out = Http.getOutputStream()) { Out.write(Body); }
            int Status = Http.getResponseCode();
            if (Route == SignIn.Route.Logout && Status == 204) return new JsonObject();
            if (Status != 200 || Http.getContentLengthLong() > 4096) throw new IOException();
            try (InputStream In = Http.getInputStream()) {
                ByteArrayOutputStream Buffer = new ByteArrayOutputStream();
                byte[] Block = new byte[1024];
                int Count;
                while ((Count = In.read(Block)) != -1) {
                    if (System.nanoTime() - Deadline >= 0 || Buffer.size() + Count > 4096) throw new IOException();
                    Buffer.write(Block, 0, Count);
                }
                return new JsonParser().parse(Buffer.toString("UTF-8")).getAsJsonObject();
            }
        } finally {
            Arrays.fill(Body, (byte) 0);
            Http.disconnect();
        }
    }
}
