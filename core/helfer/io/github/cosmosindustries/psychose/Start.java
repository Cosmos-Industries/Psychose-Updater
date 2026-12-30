package io.github.cosmosindustries.psychose;

import java.awt.BorderLayout;
import java.awt.GraphicsEnvironment;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import javax.swing.BorderFactory;
import javax.swing.JFrame;
import javax.swing.JLabel;
import javax.swing.JOptionPane;
import javax.swing.JProgressBar;
import javax.swing.SwingUtilities;
import net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper;

/**
 * Startet den Updater, bevor NeoForge die Mods einliest. So läuft er in jedem Launcher vor dem Spiel.
 * Fehler dürfen den Spielstart nie verhindern, dann startet einfach die installierte Version.
 */
public final class Start implements GraphicsBootstrapper {
    /** Der Updater meldet damit, dass Minecraft noch einmal gestartet werden muss. */
    private static final int RESTART = 3;
    /** Update nicht möglich, die letzte Zeile erklärt den Grund. Das Spiel startet trotzdem. */
    private static final int FAILED = 4;
    /** Minecraft hält Dateien offen. Es muss zugehen, danach macht der Updater weiter. */
    private static final int AFTER_EXIT = 5;

    private Path updater;
    private Path folder;
    private JFrame window;
    private boolean closed;
    private volatile String text = "Suche nach Updates";

    @Override
    public String name() {
        return "psychose";
    }

    @Override
    public void bootstrap(String[] args) {
        int code = 0;
        try {
            code = run(args);
        } catch (Exception | LinkageError e) {
            System.out.println("[Psychose] Updater nicht gestartet: " + e);
        }
        if (code == RESTART || code == FAILED || code == AFTER_EXIT) {
            if (code == AFTER_EXIT) {
                continueLater();
            }
            try {
                if (!GraphicsEnvironment.isHeadless()) {
                    JOptionPane.showMessageDialog(null, "<html><body style='width:340px'>" + text.replace("&", "&amp;").replace("<", "&lt;"), "Psychose",
                            code == FAILED ? JOptionPane.WARNING_MESSAGE : JOptionPane.INFORMATION_MESSAGE);
                }
            } catch (Exception | LinkageError e) {
                System.out.println("[Psychose] " + text);
            }
            if (code != FAILED) {
                System.exit(0);
            }
        }
    }

    private int run(String[] args) throws Exception {
        Path dir = Path.of(value(args, "--gameDir", ".")).toAbsolutePath().normalize();
        Path file = dir.resolve(".psychose/start");
        if (!Files.isRegularFile(file)) {
            return 0;
        }
        Path exe = dir.resolve(".psychose").resolve(Files.readString(file).strip());
        if (!Files.isRegularFile(exe)) {
            System.out.println("[Psychose] Updater fehlt: " + exe);
            return 0;
        }
        updater = exe;
        folder = dir;
        Process p = new ProcessBuilder(List.of(exe.toString(), "before-start", "--dir", dir.toString(), "--in-game", value(args, "--fml.neoForgeVersion", "unbekannt")))
                .redirectErrorStream(true).start();
        p.getOutputStream().close();
        Thread show = new Thread(this::showLater, "Psychose-Fenster");
        show.setDaemon(true);
        show.start();
        try (BufferedReader in = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
            for (String line; (line = in.readLine()) != null; ) {
                System.out.println("[Psychose] " + line);
                if (!line.isBlank()) {
                    text = line.strip();
                }
            }
        } finally {
            show.interrupt();
            show.join();
            close();
        }
        return p.waitFor();
    }

    /** Läuft ohne Verbindung zu diesem Programm weiter und wartet, bis es beendet ist. */
    private void continueLater() {
        try {
            new ProcessBuilder(List.of(updater.toString(), "before-start", "--dir", folder.toString(), "--after", Long.toString(ProcessHandle.current().pid())))
                    .redirectOutput(ProcessBuilder.Redirect.DISCARD).redirectError(ProcessBuilder.Redirect.DISCARD).start().getOutputStream().close();
        } catch (Exception e) {
            System.out.println("[Psychose] Update nach dem Beenden nicht möglich: " + e);
        }
    }

    private static String value(String[] args, String name, String other) {
        for (int i = 0; i + 1 < args.length; i++) {
            if (args[i].equals(name)) {
                return args[i + 1];
            }
        }
        return other;
    }

    /** Ein Fenster erscheint nur, wenn es wirklich etwas zu warten gibt. */
    private void showLater() {
        try {
            Thread.sleep(900);
            if (GraphicsEnvironment.isHeadless()) {
                return;
            }
            JLabel label = new JLabel(text);
            SwingUtilities.invokeAndWait(() -> open(label));
            while (true) {
                Thread.sleep(80);
                String now = text;
                SwingUtilities.invokeLater(() -> label.setText(now));
            }
        } catch (InterruptedException e) {
            // Updater ist fertig
        } catch (Exception | LinkageError e) {
            System.out.println("[Psychose] Kein Fenster möglich: " + e);
        }
    }

    private void open(JLabel label) {
        if (closed) {
            return;
        }
        window = new JFrame("Psychose wird aktualisiert");
        window.setDefaultCloseOperation(JFrame.DO_NOTHING_ON_CLOSE);
        JProgressBar bar = new JProgressBar();
        bar.setIndeterminate(true);
        label.setBorder(BorderFactory.createEmptyBorder(0, 0, 12, 0));
        var box = new javax.swing.JPanel(new BorderLayout());
        box.setBorder(BorderFactory.createEmptyBorder(20, 24, 20, 24));
        box.add(label, BorderLayout.CENTER);
        box.add(bar, BorderLayout.SOUTH);
        window.setContentPane(box);
        window.setSize(520, 130);
        window.setLocationRelativeTo(null);
        window.setVisible(true);
    }

    private void close() {
        try {
            Runnable shut = () -> {
                closed = true;
                if (window != null) {
                    window.dispose();
                }
            };
            if (!GraphicsEnvironment.isHeadless()) {
                SwingUtilities.invokeAndWait(shut);
            }
        } catch (Exception | LinkageError e) {
            // nichts offen
        }
    }
}
