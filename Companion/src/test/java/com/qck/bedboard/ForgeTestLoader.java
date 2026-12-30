package com.qck.bedboard;

import java.io.File;
import java.net.URL;
import java.lang.reflect.InvocationTargetException;
import net.minecraft.launchwrapper.LaunchClassLoader;

/** Give Forge the same loader type it expects in 1.8.9, without booting the game. */
public final class ForgeTestLoader {
    public static void main(String[] Args) throws Throwable {
        String[] Paths = System.getProperty("java.class.path").split(File.pathSeparator);
        URL[] Urls = new URL[Paths.length];
        for (int I = 0; I < Paths.length; I++) {
            Urls[I] = new File(Paths[I]).toURI().toURL();
        }
        try (LaunchClassLoader Loader = new LaunchClassLoader(Urls)) {
            Thread.currentThread().setContextClassLoader(Loader);
            Class<?> Test = Loader.loadClass("com.qck.bedboard.CompanionTest");
            Test.getMethod("main", String[].class).invoke(null, (Object) Args);
        } catch (InvocationTargetException Failure) {
            throw Failure.getCause();
        }
    }
}
