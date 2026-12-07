import java.io.IOException;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.MethodModel;
import java.lang.reflect.AccessFlag;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.jar.Attributes;
import java.util.jar.JarEntry;
import java.util.jar.JarOutputStream;
import java.util.jar.Manifest;
import javax.tools.ForwardingJavaFileObject;
import javax.tools.JavaFileObject;
import javax.tools.ToolProvider;

/// Compiles the student's files into one jar, which runs their only class with a `main` method
class Compile {
    // One file: the judge could not delete the directories of a package, which another user owns
    private static final Path JAR = Path.of("/build/main.jar");
    private static final Set<String> MAIN_TYPES = Set.of("([Ljava/lang/String;)V", "()V");

    public static void main(String[] sources) throws IOException {
        Path classes = Files.createTempDirectory("classes");
        if (!compile(sources, classes)) {
            System.exit(1);
        }
        List<Path> files;
        try (var walk = Files.walk(classes)) {
            files = walk.filter(Files::isRegularFile).sorted().toList();
        }
        List<String> mains = classesWithMain(files);
        if (mains.size() != 1) {
            System.err.println(mains.isEmpty()
                    ? "error: no class has a main method"
                    : "error: only one class may have a main method, found in " + String.join(", ", mains));
            System.exit(1);
        }
        writeJar(classes, files, mains.getFirst());
    }

    private static boolean compile(String[] sources, Path classes) throws IOException {
        var compiler = ToolProvider.getSystemJavaCompiler();
        try (var manager = compiler.getStandardFileManager(null, null, null)) {
            var units = new ArrayList<JavaFileObject>();
            manager.getJavaFileObjects(sources).forEach(file -> units.add(new AnyClassName(file)));
            // No annotation processor: it would run the student's code here
            var options = List.of("-d", classes.toString(), "-proc:none");
            return compiler.getTask(null, manager, null, options, null, units).call();
        }
    }

    /// Lets `Main.java` declare `public class Sum`, as `java Main.java` does
    private static class AnyClassName extends ForwardingJavaFileObject<JavaFileObject> {
        AnyClassName(JavaFileObject file) {
            super(file);
        }

        @Override
        public boolean isNameCompatible(String simpleName, Kind kind) {
            return kind == Kind.SOURCE;
        }
    }

    private static List<String> classesWithMain(List<Path> files) throws IOException {
        var mains = new ArrayList<String>();
        for (Path file : files) {
            ClassModel model = ClassFile.of().parse(file);
            if (model.methods().stream().anyMatch(Compile::isMain)) {
                mains.add(model.thisClass().asInternalName().replace('/', '.'));
            }
        }
        return mains;
    }

    private static boolean isMain(MethodModel method) {
        return method.methodName().equalsString("main")
                && MAIN_TYPES.contains(method.methodType().stringValue())
                && !method.flags().has(AccessFlag.PRIVATE)
                && !method.flags().has(AccessFlag.ABSTRACT);
    }

    private static void writeJar(Path classes, List<Path> files, String main) throws IOException {
        var manifest = new Manifest();
        manifest.getMainAttributes().put(Attributes.Name.MANIFEST_VERSION, "1.0");
        manifest.getMainAttributes().put(Attributes.Name.MAIN_CLASS, main);
        try (var jar = new JarOutputStream(Files.newOutputStream(JAR), manifest)) {
            for (Path file : files) {
                jar.putNextEntry(new JarEntry(classes.relativize(file).toString()));
                Files.copy(file, jar);
            }
        }
    }
}
