#include <QApplication>
#include <cstdio>
#include "studio_window.h"

int main(int argc, char *argv[]) {
    QApplication app(argc, argv);
    printf("[QT6-STUDIO] qt=%s platform=%s\n", qVersion(),
           app.platformName().toUtf8().constData());
    fflush(stdout);
    StudioWindow w;
    w.show();
    return app.exec();
}
