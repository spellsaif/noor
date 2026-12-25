#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#include <string.h>
#ifdef _MSC_VER
#pragma comment(lib, "ws2_32.lib")
#endif
static void __noor_net_wsa_init(void) {
    static int done = 0;
    if (!done) {
        WSADATA wsa;
        if (WSAStartup(MAKEWORD(2, 2), &wsa) == 0) done = 1;
    }
}
int noor_net_tcp_connect(const char *host, int port) {
    __noor_net_wsa_init();
    if (!host || port <= 0 || port > 65535) return -1;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    struct addrinfo *res = 0;
    if (getaddrinfo(host, port_str, &hints, &res) != 0 || !res) return -1;
    SOCKET fd = INVALID_SOCKET;
    for (struct addrinfo *rp = res; rp != 0; rp = rp->ai_next) {
        fd = socket(rp->ai_family, rp->ai_socktype, rp->ai_protocol);
        if (fd == INVALID_SOCKET) continue;
        if (connect(fd, rp->ai_addr, (int)rp->ai_addrlen) == 0) break;
        closesocket(fd);
        fd = INVALID_SOCKET;
    }
    freeaddrinfo(res);
    return (fd == INVALID_SOCKET) ? -1 : (int)fd;
}
int noor_net_tcp_bind(const char *host, int port) {
    __noor_net_wsa_init();
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    SOCKET fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == INVALID_SOCKET) return -1;
    int opt = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char *)&opt, (int)sizeof(opt));
    if (bind(fd, (const struct sockaddr *)&sa, (int)sizeof(sa)) != 0) {
        closesocket(fd);
        return -1;
    }
    if (listen(fd, 128) != 0) {
        closesocket(fd);
        return -1;
    }
    return (int)fd;
}
int noor_net_tcp_local_port(int fd) {
    struct sockaddr_in sa;
    int len = (int)sizeof(sa);
    memset(&sa, 0, sizeof(sa));
    if (getsockname((SOCKET)fd, (struct sockaddr *)&sa, &len) != 0) return -1;
    return (int)ntohs(sa.sin_port);
}
int noor_net_tcp_accept(int fd) {
    /* Winsock2 SO_RCVTIMEO does not apply to accept(); poll first when set. */
    DWORD tv = 0;
    int tvlen = (int)sizeof(tv);
    if (getsockopt((SOCKET)fd, SOL_SOCKET, SO_RCVTIMEO, (char *)&tv, &tvlen) == 0 && tv > 0) {
        WSAPOLLFD pfd;
        pfd.fd = (SOCKET)fd;
        pfd.events = POLLIN;
        pfd.revents = 0;
        int rc = WSAPoll(&pfd, 1, (int)tv);
        if (rc <= 0) return -1;
    }
    SOCKET c = accept((SOCKET)fd, 0, 0);
    return (c == INVALID_SOCKET) ? -1 : (int)c;
}
long long noor_net_tcp_recv(int fd, void *buf, noor_usize len) {
    int n = recv((SOCKET)fd, (char *)buf, (int)len, 0);
    if (n < 0 && WSAGetLastError() == WSAETIMEDOUT) return -2LL;
    return (long long)n;
}
long long noor_net_tcp_send(int fd, void *buf, noor_usize len) {
    return (long long)send((SOCKET)fd, (const char *)buf, (int)len, 0);
}
int noor_net_tcp_close(int fd) {
    return closesocket((SOCKET)fd);
}
int noor_net_tcp_set_read_timeout(int fd, long long ms) {
    if (fd < 0 || ms < 0) return -1;
    DWORD tv = (DWORD)ms;
    return setsockopt((SOCKET)fd, SOL_SOCKET, SO_RCVTIMEO, (const char *)&tv, (int)sizeof(tv)) == 0 ? 0 : -1;
}
int noor_net_tcp_set_write_timeout(int fd, long long ms) {
    if (fd < 0 || ms < 0) return -1;
    DWORD tv = (DWORD)ms;
    return setsockopt((SOCKET)fd, SOL_SOCKET, SO_SNDTIMEO, (const char *)&tv, (int)sizeof(tv)) == 0 ? 0 : -1;
}
int noor_net_tcp_set_nodelay(int fd, int enabled) {
    if (fd < 0) return -1;
    int opt = enabled ? 1 : 0;
    return setsockopt((SOCKET)fd, IPPROTO_TCP, TCP_NODELAY, (const char *)&opt, (int)sizeof(opt)) == 0 ? 0 : -1;
}
int noor_net_udp_bind(const char *host, int port) {
    __noor_net_wsa_init();
    if (port < 0 || port > 65535) return -1;
    SOCKET fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd == INVALID_SOCKET) return -1;
    int yes = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char *)&yes, sizeof(yes));
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((unsigned short)port);
    if (!host || host[0] == '\0' || strcmp(host, "0.0.0.0") == 0) {
        addr.sin_addr.s_addr = htonl(INADDR_ANY);
    } else if (strcmp(host, "localhost") == 0) {
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    } else if (inet_pton(AF_INET, host, &addr.sin_addr) != 1) {
        closesocket(fd);
        return -1;
    }
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        closesocket(fd);
        return -1;
    }
    return (int)fd;
}
long long noor_net_udp_send_to(int fd, const char *host, int port, void *buf, noor_usize len) {
    if (fd < 0 || !host || port < 0 || port > 65535) return -1LL;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_DGRAM;
    struct addrinfo *res = NULL;
    if (getaddrinfo(host, port_str, &hints, &res) != 0 || !res) return -1LL;
    long long sent = -1LL;
    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        int n = sendto((SOCKET)fd, (const char *)buf, (int)len, 0, rp->ai_addr, (int)rp->ai_addrlen);
        if (n >= 0) { sent = (long long)n; break; }
    }
    freeaddrinfo(res);
    return sent;
}
long long noor_net_udp_recv_from(int fd, void *buf, noor_usize len, void *peer_buf, noor_usize peer_cap) {
    if (fd < 0) return -1LL;
    struct sockaddr_storage ss;
    int slen = (int)sizeof(ss);
    int n = recvfrom((SOCKET)fd, (char *)buf, (int)len, 0, (struct sockaddr *)&ss, &slen);
    if (n < 0) {
        int err = WSAGetLastError();
        if (err == WSAETIMEDOUT || err == WSAEWOULDBLOCK) return -2LL;
        return -1LL;
    }
    if (peer_buf && peer_cap > 0) {
        char hbuf[64];
        int pport = 0;
        hbuf[0] = '\0';
        if (ss.ss_family == AF_INET) {
            struct sockaddr_in *a4 = (struct sockaddr_in *)&ss;
            inet_ntop(AF_INET, &a4->sin_addr, hbuf, sizeof(hbuf));
            pport = (int)ntohs(a4->sin_port);
        } else if (ss.ss_family == AF_INET6) {
            struct sockaddr_in6 *a6 = (struct sockaddr_in6 *)&ss;
            inet_ntop(AF_INET6, &a6->sin6_addr, hbuf, sizeof(hbuf));
            pport = (int)ntohs(a6->sin6_port);
        }
        snprintf((char *)peer_buf, (size_t)peer_cap, "%s\t%d", hbuf, pport);
    }
    return (long long)n;
}
void noor_net_tcp_set_nonblocking(int fd) {
    if (fd >= 0) {
        u_long mode = 1;
        ioctlsocket((SOCKET)fd, FIONBIO, &mode);
    }
}
int noor_net_tcp_bind_nb(const char *host, int port) {
    int fd = noor_net_tcp_bind(host, port);
    if (fd >= 0) {
        u_long mode = 1;
        ioctlsocket((SOCKET)fd, FIONBIO, &mode);
    }
    return fd;
}
int noor_net_tcp_accept_nb(int fd) {
    SOCKET c = accept((SOCKET)fd, 0, 0);
    if (c == INVALID_SOCKET) {
        return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2 : -1;
    }
    u_long mode = 1;
    ioctlsocket(c, FIONBIO, &mode);
    return (int)c;
}
long long noor_net_tcp_recv_nb(int fd, void *buf, noor_usize len) {
    int n = recv((SOCKET)fd, (char *)buf, (int)len, 0);
    if (n < 0) return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2LL : -1LL;
    return (long long)n;
}
long long noor_net_tcp_send_nb(int fd, void *buf, noor_usize len) {
    int n = send((SOCKET)fd, (const char *)buf, (int)len, 0);
    if (n < 0) return (WSAGetLastError() == WSAEWOULDBLOCK) ? -2LL : -1LL;
    return (long long)n;
}
#else
#include <sys/socket.h>
#include <sys/time.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <arpa/inet.h>
#include <netdb.h>
#include <unistd.h>
#include <fcntl.h>
#include <poll.h>
#include <errno.h>
#include <string.h>
int noor_net_tcp_connect(const char *host, int port) {
    if (!host || port <= 0 || port > 65535) return -1;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    struct addrinfo *res = 0;
    if (getaddrinfo(host, port_str, &hints, &res) != 0 || !res) return -1;
    int fd = -1;
    for (struct addrinfo *rp = res; rp != 0; rp = rp->ai_next) {
        fd = socket(rp->ai_family, rp->ai_socktype, rp->ai_protocol);
        if (fd < 0) continue;
#ifdef SO_NOSIGPIPE
        int nosig = 1;
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
        if (connect(fd, rp->ai_addr, (socklen_t)rp->ai_addrlen) == 0) break;
        close(fd);
        fd = -1;
    }
    freeaddrinfo(res);
    return fd;
}
int noor_net_tcp_bind(const char *host, int port) {
    struct sockaddr_in sa;
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &sa.sin_addr) != 1) return -1;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    int opt = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &opt, (socklen_t)sizeof(opt));
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    if (bind(fd, (const struct sockaddr *)&sa, (socklen_t)sizeof(sa)) < 0) {
        close(fd);
        return -1;
    }
    if (listen(fd, 128) < 0) {
        close(fd);
        return -1;
    }
    return fd;
}
int noor_net_tcp_local_port(int fd) {
    struct sockaddr_in sa;
    socklen_t len = (socklen_t)sizeof(sa);
    memset(&sa, 0, sizeof(sa));
    if (getsockname(fd, (struct sockaddr *)&sa, &len) < 0) return -1;
    return (int)ntohs(sa.sin_port);
}
int noor_net_tcp_accept(int fd) {
    /* On macOS/BSD, SO_RCVTIMEO does not apply to accept(); poll first when set. */
    struct timeval tv;
    socklen_t tvlen = (socklen_t)sizeof(tv);
    memset(&tv, 0, sizeof(tv));
    if (getsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, &tvlen) == 0 && (tv.tv_sec > 0 || tv.tv_usec > 0)) {
        long long timeout_ms = (long long)tv.tv_sec * 1000LL + (long long)(tv.tv_usec / 1000);
        if (timeout_ms <= 0) timeout_ms = 1;
        struct pollfd pfd;
        pfd.fd = fd;
        pfd.events = POLLIN;
        pfd.revents = 0;
        int rc = poll(&pfd, 1, (int)timeout_ms);
        if (rc == 0) {
            errno = ETIMEDOUT;
            return -1;
        }
        if (rc < 0) {
            return -1;
        }
    }
    int c = accept(fd, 0, 0);
#ifdef SO_NOSIGPIPE
    if (c >= 0) {
        int nosig = 1;
        setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
    }
#endif
    return c;
}
long long noor_net_tcp_recv(int fd, void *buf, noor_usize len) {
    long long n = (long long)recv(fd, buf, len, 0);
    if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return -2LL;
    return n;
}
long long noor_net_tcp_send(int fd, void *buf, noor_usize len) {
#ifdef MSG_NOSIGNAL
    return (long long)send(fd, buf, len, MSG_NOSIGNAL);
#else
    return (long long)send(fd, buf, len, 0);
#endif
}
int noor_net_tcp_close(int fd) {
    return close(fd);
}
int noor_net_tcp_set_read_timeout(int fd, long long ms) {
    if (fd < 0 || ms < 0) return -1;
    struct timeval tv;
    tv.tv_sec = (time_t)(ms / 1000LL);
    tv.tv_usec = (suseconds_t)((ms % 1000LL) * 1000LL);
    return setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, (socklen_t)sizeof(tv)) == 0 ? 0 : -1;
}
int noor_net_tcp_set_write_timeout(int fd, long long ms) {
    if (fd < 0 || ms < 0) return -1;
    struct timeval tv;
    tv.tv_sec = (time_t)(ms / 1000LL);
    tv.tv_usec = (suseconds_t)((ms % 1000LL) * 1000LL);
    return setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, (socklen_t)sizeof(tv)) == 0 ? 0 : -1;
}
int noor_net_tcp_set_nodelay(int fd, int enabled) {
    if (fd < 0) return -1;
    int opt = enabled ? 1 : 0;
    return setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &opt, (socklen_t)sizeof(opt)) == 0 ? 0 : -1;
}
int noor_net_udp_bind(const char *host, int port) {
    if (port < 0 || port > 65535) return -1;
    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd < 0) return -1;
    int yes = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof(yes));
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((uint16_t)port);
    if (!host || host[0] == '\0' || strcmp(host, "0.0.0.0") == 0) {
        addr.sin_addr.s_addr = htonl(INADDR_ANY);
    } else if (strcmp(host, "localhost") == 0) {
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    } else if (inet_pton(AF_INET, host, &addr.sin_addr) != 1) {
        close(fd);
        return -1;
    }
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    return fd;
}
long long noor_net_udp_send_to(int fd, const char *host, int port, void *buf, noor_usize len) {
    if (fd < 0 || !host || port < 0 || port > 65535) return -1LL;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_DGRAM;
    struct addrinfo *res = NULL;
    if (getaddrinfo(host, port_str, &hints, &res) != 0 || !res) return -1LL;
    long long sent = -1LL;
    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        ssize_t n = sendto(fd, buf, (size_t)len, 0, rp->ai_addr, rp->ai_addrlen);
        if (n >= 0) { sent = (long long)n; break; }
    }
    freeaddrinfo(res);
    return sent;
}
long long noor_net_udp_recv_from(int fd, void *buf, noor_usize len, void *peer_buf, noor_usize peer_cap) {
    if (fd < 0) return -1LL;
    struct sockaddr_storage ss;
    socklen_t slen = (socklen_t)sizeof(ss);
    ssize_t n = recvfrom(fd, buf, (size_t)len, 0, (struct sockaddr *)&ss, &slen);
    if (n < 0) {
        if (errno == EAGAIN || errno == EWOULDBLOCK) return -2LL;
        return -1LL;
    }
    if (peer_buf && peer_cap > 0) {
        char hbuf[64];
        int pport = 0;
        hbuf[0] = '\0';
        if (ss.ss_family == AF_INET) {
            struct sockaddr_in *a4 = (struct sockaddr_in *)&ss;
            inet_ntop(AF_INET, &a4->sin_addr, hbuf, sizeof(hbuf));
            pport = (int)ntohs(a4->sin_port);
        } else if (ss.ss_family == AF_INET6) {
            struct sockaddr_in6 *a6 = (struct sockaddr_in6 *)&ss;
            inet_ntop(AF_INET6, &a6->sin6_addr, hbuf, sizeof(hbuf));
            pport = (int)ntohs(a6->sin6_port);
        }
        snprintf((char *)peer_buf, (size_t)peer_cap, "%s\t%d", hbuf, pport);
    }
    return (long long)n;
}
void noor_net_tcp_set_nonblocking(int fd) {
    if (fd >= 0) {
        int fl = fcntl(fd, F_GETFL, 0);
        if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
}
int noor_net_tcp_bind_nb(const char *host, int port) {
    int fd = noor_net_tcp_bind(host, port);
    if (fd >= 0) {
        int fl = fcntl(fd, F_GETFL, 0);
        if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    }
    return fd;
}
int noor_net_tcp_accept_nb(int fd) {
    int c = accept(fd, 0, 0);
    if (c < 0) {
        return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2 : -1;
    }
    int fl = fcntl(c, F_GETFL, 0);
    if (fl >= 0) fcntl(c, F_SETFL, fl | O_NONBLOCK);
#ifdef SO_NOSIGPIPE
    int nosig = 1;
    setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &nosig, (socklen_t)sizeof(nosig));
#endif
    return c;
}
long long noor_net_tcp_recv_nb(int fd, void *buf, noor_usize len) {
#ifdef MSG_DONTWAIT
    long long n = (long long)recv(fd, buf, len, MSG_DONTWAIT);
#else
    long long n = (long long)recv(fd, buf, len, 0);
#endif
    if (n < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2LL : -1LL;
    return n;
}
long long noor_net_tcp_send_nb(int fd, void *buf, noor_usize len) {
#if defined(MSG_NOSIGNAL) && defined(MSG_DONTWAIT)
    long long n = (long long)send(fd, buf, len, MSG_NOSIGNAL | MSG_DONTWAIT);
#elif defined(MSG_DONTWAIT)
    long long n = (long long)send(fd, buf, len, MSG_DONTWAIT);
#elif defined(MSG_NOSIGNAL)
    long long n = (long long)send(fd, buf, len, MSG_NOSIGNAL);
#else
    long long n = (long long)send(fd, buf, len, 0);
#endif
    if (n < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? -2LL : -1LL;
    return n;
}
#endif
