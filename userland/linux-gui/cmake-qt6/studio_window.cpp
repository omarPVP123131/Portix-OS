#include "studio_window.h"
#include <QClipboard>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QVBoxLayout>
#include <QWidget>
#include <cstdio>

StudioWindow::StudioWindow(QWidget *parent) : QMainWindow(parent) {
    setWindowTitle("Portix Qt6 Studio (CMake + Qt6)");
    // Tamano FIJO: con resize() libre, Qt eleva la ventana al minimo de su
    // contenido (622x316 con las fuentes del invitado) y tapaba por completo
    // la ventana del slot 1 (titulo y boton X): los clics de la sonda en
    // (700,224) y (859,224) se consumian como input del cliente Qt6 y las
    // fases 5b/5d no podian tocar GTK4. Con 320x250 en (340,190) el borde
    // derecho queda en x=660, lejos de ambos puntos.
    setFixedSize(320, 250);
    auto *central = new QWidget(this);
    auto *layout = new QVBoxLayout(central);
    info_ = new QLabel(QString("Qt %1 | Wayland wl_shm | AUTOMOC").arg(qVersion()), central);
    status_ = new QLabel(central);
    auto *btn = new QPushButton("+1 Evento / Tema (T)", central);
    auto *quit = new QPushButton("Salir Limpio (Q)", central);
    layout->addWidget(info_);
    layout->addWidget(status_);
    layout->addWidget(btn);
    layout->addWidget(quit);
    setCentralWidget(central);
    connect(btn, &QPushButton::clicked, this, [this] { step_event(); });
    connect(quit, &QPushButton::clicked, this, [this] { write_state("salir_boton"); close(); });
    write_state("inicio");
    status_->setText("Eventos procesados: 0 | Modo visual: Zafiro Portix");
}

void StudioWindow::write_state(const QString &reason) {
    FILE *f = fopen("/tmp/qt6-studio-state", "w");
    if (!f) return;
    fprintf(f, "app=org.portix.Qt6Studio\nqt=%s\nplatform=wayland\neventos=%d\ntema=%d\nmotivo=%s\n",
            qVersion(), events_, alt_theme_ ? 1 : 0, reason.toUtf8().constData());
    fclose(f);
}

void StudioWindow::step_event() {
    events_++;
    alt_theme_ = !alt_theme_;
    status_->setText(QString("Eventos procesados: %1 | Modo visual: %2")
                         .arg(events_)
                         .arg(alt_theme_ ? "Esmeralda Alto Contraste" : "Zafiro Portix"));
    setStyleSheet(alt_theme_ ? "QMainWindow { background: #064e3b; color: #ecfdf5; }"
                             : "QMainWindow { background: #0f172a; color: #f8fafc; }");
    write_state("evento");
    printf("[QT6-STUDIO] evento=%d tema=%d\n", events_, alt_theme_ ? 1 : 0);
    fflush(stdout);
}

void StudioWindow::keyPressEvent(QKeyEvent *event) {
    const QString text = event->text();
    if (text == "t" || text == "T" || text == " ") { step_event(); return; }
    if (text == "c" || text == "C") {
        QGuiApplication::clipboard()->setText("PORTIX-QT6-CLIP-2026");
        printf("[QT6-STUDIO] clipboard_copy=PORTIX-QT6-CLIP-2026\n"); fflush(stdout);
        return;
    }
    if (text == "v" || text == "V") {
        printf("[QT6-STUDIO] clipboard_paste=%s\n",
               QGuiApplication::clipboard()->text().toUtf8().constData()); fflush(stdout);
        return;
    }
    if (text == "q" || text == "Q") { write_state("salir_tecla"); close(); return; }
    QMainWindow::keyPressEvent(event);
}
