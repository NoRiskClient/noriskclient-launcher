package gg.norisk.friends.calls;

import java.nio.charset.StandardCharsets;
import java.nio.file.Paths;

public class NativeCalls {
    public static native boolean command(String json);

    public static native boolean frame(byte[] body);

    public static native byte[] next();

    public static void main(String[] args) {
        System.load(Paths.get(args[0]).toAbsolutePath().toString());
        require(!command("not json"), "broken commands are refused");
        require(command("{\"type\":\"account\",\"uuid\":\"00000000-0000-0000-0000-000000000001\",\"name\":\"Smoke\"}"), "commands are accepted");
        String first = new String(next(), StandardCharsets.UTF_8);
        require(first.contains("\"type\":\"state\""), "the library answers with its state, got " + first);
        System.out.println("library works on " + System.getProperty("os.name") + " " + System.getProperty("os.arch"));
    }

    private static void require(boolean holds, String expectation) {
        if (!holds) throw new AssertionError(expectation);
    }
}
