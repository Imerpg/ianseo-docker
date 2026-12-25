FROM php:8.3-apache-bookworm

COPY --from=mlocati/php-extension-installer:2 /usr/bin/install-php-extensions /usr/local/bin/

# Install runtime dependencies and clean apt cache
# hadolint ignore=DL3008
RUN apt-get update && apt-get install -y --no-install-recommends \
    unzip \
    curl \
    jq \
    default-mysql-client \
    && rm -rf /var/lib/apt/lists/*

# Install required PHP extensions (including Imagick & OPcache) and apply production php.ini baseline
RUN install-php-extensions \
    intl \
    gd \
    mysqli \
    pdo_mysql \
    zip \
    gettext \
    imagick \
    opcache \
    && cp "$PHP_INI_DIR/php.ini-production" "$PHP_INI_DIR/php.ini"

# Apply Ianseo PHP overrides
COPY web/php.ini /usr/local/etc/php/conf.d/99-ianseo.ini

# Configure Apache (enable headers, deflate, expires, rewrite, substitute and load config after security.conf)
COPY web/ianseo.conf /etc/apache2/conf-available/z-ianseo.conf
COPY web/ianseo-overlay.conf /etc/apache2/conf-available/z-ianseo-overlay.conf
COPY web/overlay /usr/local/share/ianseo-overlay
RUN a2enmod headers deflate expires rewrite substitute && a2enconf z-ianseo

# Entrypoint and competition backup/import tools
COPY web/web_prep.sh /usr/local/bin/web_prep.sh
COPY web/ianseo-backup.sh /usr/local/bin/ianseo-backup
COPY web/ianseo_backup.php /usr/local/lib/ianseo/ianseo_backup.php
RUN sed -i 's/\r$//' /usr/local/bin/web_prep.sh /usr/local/bin/ianseo-backup \
    && chmod +x /usr/local/bin/web_prep.sh /usr/local/bin/ianseo-backup \
    && mkdir -p /backups

ENTRYPOINT ["/usr/local/bin/web_prep.sh"]
