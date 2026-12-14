import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

// The transient game token travels over a child-only stdin pipe, never the OS command line.
public final class RedTickBootstrap {
    public static void main(String[] args) throws Exception {
        if (args.length == 0 || !(args[0].equals("net.minecraft.client.main.Main")
                || args[0].equals("cpw.mods.bootstraplauncher.BootstrapLauncher")
                || args[0].equals("net.fabricmc.loader.impl.launch.knot.KnotClient"))) {
            throw new IllegalArgumentException("Unknown entry point");
        }
        String token;
        try (BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.US_ASCII))) {
            token = reader.readLine();
        }
        if (token == null || token.trim().isEmpty()) throw new IllegalStateException("Missing session");
        String[] params = Arrays.copyOfRange(args, 1, args.length + 2);
        params[params.length - 2] = "--accessToken";
        params[params.length - 1] = token;
        Class.forName(args[0]).getMethod("main", String[].class).invoke(null, (Object) params);
    }
}

// Java 8 predates --dry-run. Load only the pinned entry point, without running static initializers.
final class RedTickProbe {
    public static void main(String[] args) throws Exception {
        Class.forName("net.minecraft.client.main.Main", false, RedTickProbe.class.getClassLoader());
    }
}
