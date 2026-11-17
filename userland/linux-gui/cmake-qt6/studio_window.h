#pragma once
#include <QMainWindow>
#include <QLabel>
#include <QPushButton>
#include <QString>

class StudioWindow : public QMainWindow {
    Q_OBJECT
public:
    explicit StudioWindow(QWidget *parent = nullptr);
protected:
    void keyPressEvent(QKeyEvent *event) override;
private:
    void step_event();
    void write_state(const QString &reason);
    QLabel *status_ = nullptr;
    QLabel *info_ = nullptr;
    int events_ = 0;
    bool alt_theme_ = false;
};
