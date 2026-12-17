#include <QApplication>
#include <QLineEdit>
#include <QVBoxLayout>
#include <QWidget>
#include <cstdio>
int main(int argc, char **argv) {
    QApplication a(argc, argv);
    QWidget w; w.setWindowTitle("probe-qt6"); w.resize(500, 200);
    auto *l = new QVBoxLayout(&w); l->setContentsMargins(40, 40, 40, 40);
    auto *e = new QLineEdit; e->setPlaceholderText("email"); e->setInputMethodHints(Qt::ImhEmailCharactersOnly);
    auto *p = new QLineEdit; p->setEchoMode(QLineEdit::Password); p->setPlaceholderText("password");
    QObject::connect(e, &QLineEdit::textChanged, [](const QString &t) { printf("email '%s'\n", t.toUtf8().constData()); fflush(stdout); });
    QObject::connect(p, &QLineEdit::textChanged, [](const QString &t) { printf("password '%s'\n", t.toUtf8().constData()); fflush(stdout); });
    l->addWidget(e); l->addWidget(p); w.show(); return a.exec();
}
