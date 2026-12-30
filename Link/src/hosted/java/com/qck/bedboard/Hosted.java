package com.qck.bedboard;

import com.mojang.authlib.GameProfile;
import com.mojang.authlib.minecraft.MinecraftSessionService;
import java.io.IOException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import net.minecraft.client.Minecraft;
import net.minecraft.client.settings.KeyBinding;
import net.minecraft.util.Session;
import net.minecraftforge.fml.client.registry.ClientRegistry;

/** The game tick only handles consent and account changes. All service I/O runs on a daemon. */
final class Hosted implements Link.Portal {
    private final KeyBinding Confirm = new KeyBinding("Confirm Bedboard pairing", 0, "Bedboard");
    private final SignIn Login = new SignIn(new Gateway(), DashboardBuild.Host);
    private final ExecutorService Worker = Executors.newSingleThreadExecutor(Job -> {
        Thread Thread = new Thread(Job, "Bedboard-Account");
        Thread.setDaemon(true);
        return Thread;
    });

    private String Binding;
    private String Reply;
    private long Until;
    private boolean Started;
    private boolean Busy;
    private SignIn.Grant Grant;
    private Session Owner;

    Hosted() { ClientRegistry.registerKeyBinding(Confirm); }

    @Override public synchronized void Offer(String Next) {
        if (Next.equals(Binding)) return;
        Clear();
        Binding = Next;
        Until = System.nanoTime() + TimeUnit.SECONDS.toNanos(120);
    }

    @Override public synchronized String Poll() {
        String Line = Reply;
        Reply = null;
        return Line;
    }

    @Override public synchronized void Clear() {
        if (Grant != null) {
            SignIn.Grant Old = Grant;
            Worker.execute(() -> Login.Revoke(Old));
        }
        Binding = null;
        Owner = null;
        Reply = null;
        Grant = null;
        Started = Busy = false;
    }

    private synchronized void Failed(String Attempt) {
        if (!Attempt.equals(Binding)) return;
        Clear();
        Binding = Attempt;
        Started = true;
        Reply = "!" + Attempt + " -";
    }

    private synchronized boolean Active(String Attempt, Session Session) {
        return Attempt.equals(Binding) && Owner == Session && System.nanoTime() - Until < 0;
    }

    @Override public synchronized void Tick(boolean Connected) {
        boolean Pressed = false;
        while (Confirm.func_151468_f()) Pressed = true;
        if (Binding == null) return;
        Minecraft Client = Minecraft.func_71410_x();
        Session Current = Client.func_110432_I();
        String Attempt = Binding;
        if (Owner != null && Owner != Current) {
            Failed(Attempt);
            return;
        }
        long Now = System.nanoTime();
        if (Grant != null) {
            if (Now - Grant.End >= 0) Failed(Attempt);
            else if (!Busy && Now - Grant.RenewAt >= 0) {
                Busy = true;
                SignIn.Grant Previous = Grant;
                Worker.execute(() -> Renew(Attempt, Previous));
            }
            return;
        }
        if (Started || !Pressed || !Connected || Client.field_71462_r != null
                || Confirm.func_151463_i() == 0 || Current == null || Now - Until >= 0) return;
        GameProfile Profile = Current.func_148256_e();
        MinecraftSessionService Official = Client.func_152347_ac();
        if (Profile == null || Profile.getId() == null || Official == null) {
            Failed(Attempt);
            return;
        }
        Owner = Current;
        Started = true;
        Worker.execute(() -> {
            try {
                SignIn.Result Result = Login.Verify(Profile.getId().toString().replace("-", ""),
                        Profile.getName(), Attempt, Id -> {
                            if (!Active(Attempt, Current)) throw new IOException();
                            // Authlib alone uses Minecraft's credential. It never enters a Bedboard request.
                            Official.joinServer(Profile, Current.func_148254_d(), Id);
                        });
                synchronized (this) {
                    if (!Active(Attempt, Current)) {
                        Worker.execute(() -> Login.Revoke(Result.Link));
                        return;
                    }
                    Grant = Result.Link;
                    Reply = "!" + Attempt + " " + Grant.Account + " " + Result.Ticket;
                }
            } catch (Exception | LinkageError Failure) {
                Failed(Attempt);
            }
        });
    }

    private void Renew(String Attempt, SignIn.Grant Previous) {
        try {
            SignIn.Grant Next = Login.Renew(Previous);
            synchronized (this) {
                if (Grant == Previous) {
                    Grant = Next;
                    Busy = false;
                } else Worker.execute(() -> Login.Revoke(Next));
            }
        } catch (IOException | RuntimeException Failure) {
            Failed(Attempt);
        }
    }
}
