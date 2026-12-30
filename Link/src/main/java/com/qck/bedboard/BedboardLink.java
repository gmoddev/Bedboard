package com.qck.bedboard;

import com.mojang.authlib.GameProfile;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.network.NetworkPlayerInfo;
import net.minecraft.scoreboard.Score;
import net.minecraft.scoreboard.ScoreObjective;
import net.minecraft.scoreboard.ScorePlayerTeam;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraft.util.IChatComponent;
import net.minecraft.world.WorldSettings;
import net.minecraftforge.client.event.ClientChatReceivedEvent;
import net.minecraftforge.common.MinecraftForge;
import net.minecraftforge.fml.common.Mod;
import net.minecraftforge.fml.common.event.FMLInitializationEvent;
import net.minecraftforge.fml.common.event.FMLPreInitializationEvent;
import net.minecraftforge.fml.common.eventhandler.EventPriority;
import net.minecraftforge.fml.common.eventhandler.SubscribeEvent;
import net.minecraftforge.fml.common.gameevent.TickEvent;

@Mod(modid = "bedboardlink", name = "Bedboard Link", version = "2.0.0-alpha.1",
        acceptedMinecraftVersions = "[1.8.9]", acceptableRemoteVersions = "*", clientSideOnly = true)
public final class BedboardLink {
    private final Round Game = new Round();
    private final Faces Heads = new Faces();
    private int Ticks;
    private Link Connection;
    private Path Jar;
    private Object World;
    private boolean Warned;

    @Mod.EventHandler
    public void Locate(FMLPreInitializationEvent Event) {
        try {
            if (Event.getSourceFile() != null) Jar = Event.getSourceFile().toPath().toAbsolutePath().normalize();
        } catch (RuntimeException | LinkageError Failure) {
            // The standard Lunar folder is also checked by the link worker.
            Jar = null;
        }
    }

    @Mod.EventHandler
    public void Initialize(FMLInitializationEvent Ignored) {
        try {
            Connection = Link.Local(Jar);
            if (Connection == null) return;
            MinecraftForge.EVENT_BUS.register(this);
            Connection.Start();
            System.out.println("[Bedboard:Init] Local companion ready for 1.8.9.");
        } catch (RuntimeException | LinkageError Failure) {
            Warn();
        }
    }

    private void Warn() {
        if (!Warned) {
            Warned = true;
            System.err.println("[Bedboard:Client] A client feature is unavailable. No game input was changed.");
        }
    }

    private void Publish(Combat Event) {
        if (Game.Changed() || Event != null) {
            if (!Game.Active()) Heads.Clear();
            Connection.Publish(Game.Snapshot(Event));
        }
    }

    @SubscribeEvent(priority = EventPriority.LOWEST)
    public void OnChat(ClientChatReceivedEvent Event) {
        if (Event.type == 2 || Event.message == null || Connection == null || !Connection.Ready() || World == null) return;
        try {
            Minecraft Client = Minecraft.func_71410_x();
            if (Client.field_71441_e != World || !Round.IsHypixel(ServerHost(Client))) return;
            String Message = Event.message.func_150254_d();
            Publish(Game.Chat(Message, System.nanoTime() / 1000000L));
        } catch (RuntimeException | LinkageError Failure) { Warn(); }
    }

    @SubscribeEvent
    public void OnTick(TickEvent.ClientTickEvent Event) {
        if (Event.phase != TickEvent.Phase.END || Connection == null || ++Ticks % 5 != 0) return;
        try {
            Minecraft Client = Minecraft.func_71410_x();
            // Detection must work even before the desktop listener exists.
            String Host = ServerHost(Client);
            boolean OnHypixel = Connection.Observe(Host, Host == null ? null : Client.func_147114_u());
            if (!Connection.Ready()) {
                if (World != null) {
                    World = null;
                    Game.Disconnect();
                    Publish(null);
                }
                return;
            }
            if (!OnHypixel) {
                Game.Disconnect();
                World = null;
            } else {
                if (World != Client.field_71441_e) {
                    Game.Disconnect();
                    World = Client.field_71441_e;
                    Heads.Clear();
                }
                Sample(Client);
            }
            Publish(null);
        } catch (RuntimeException | LinkageError Failure) {
            Connection.Observe(null, null);
            Game.Disconnect();
            Publish(null);
            Warn();
        }
    }

    private static String ServerHost(Minecraft Client) {
        if (Client == null || Client.field_71441_e == null || Client.field_71439_g == null || Client.func_147114_u() == null) return null;
        ServerData Server = Client.func_147104_D();
        return Server == null ? null : Server.field_78845_b;
    }

    private void Sample(Minecraft Client) {
        String Self = Client.field_71439_g.func_70005_c_();
        Scoreboard Board = Client.field_71441_e.func_96441_U();
        ScoreObjective Sidebar = Board == null ? null : Board.func_96539_a(1);
        String Title = Sidebar == null ? "" : Sidebar.func_96678_d();
        List<String> Lines = new ArrayList<>();
        if (Sidebar != null && "BEDWARS".equalsIgnoreCase(Player.Plain(Title).replace(" ", ""))) {
            for (Object Item : Board.func_96534_i(Sidebar)) {
                Score Entry = (Score) Item;
                String Key = Entry.func_96653_e();
                if (Key == null || Key.startsWith("#")) continue;
                Lines.add(ScorePlayerTeam.func_96667_a(Board.func_96509_i(Key), Key));
            }
        }
        Game.Observe(Self, Title, Lines);
        if (!Game.CanReadTab()) return;
        List<Player> Visible = new ArrayList<>();
        for (NetworkPlayerInfo Info : Client.func_147114_u().func_175106_d()) {
            if (Info == null || Visible.size() >= Round.Limit) continue;
            GameProfile Profile = Info.func_178845_a();
            if (Profile == null || Profile.getName() == null) continue;
            IChatComponent Display = Info.func_178854_k();
            String Text = Display == null ? ScorePlayerTeam.func_96667_a(Info.func_178850_i(), Profile.getName())
                    : Display.func_150254_d();
            boolean Spectator = Info.func_178848_b() == WorldSettings.GameType.SPECTATOR;
            Player Row = Player.Visible(Text, Profile.getName(), Profile.getId(), Self, Spectator);
            if (Row != null) Visible.add(Row.Id.isEmpty() ? Row : Row.WithHead(Heads.Read(Client, Info)));
        }
        Game.Merge(Visible);
    }
}
