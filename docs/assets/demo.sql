CREATE TABLE customers (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT COMMENT 'Customer ID',
  email VARCHAR(255) NOT NULL COMMENT 'Login email',
  name VARCHAR(80) NOT NULL COMMENT 'Display name',
  grade ENUM('basic','silver','gold') NOT NULL DEFAULT 'basic' COMMENT 'Membership grade',
  created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT 'Sign-up time',
  PRIMARY KEY (id),
  UNIQUE KEY uq_customers_email (email)
) COMMENT='People who buy things';
CREATE TABLE products (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT COMMENT 'Product ID',
  sku VARCHAR(32) NOT NULL COMMENT 'Stock keeping unit',
  name VARCHAR(200) NOT NULL COMMENT 'Product name',
  price DECIMAL(10,2) NOT NULL COMMENT 'Price including tax',
  stock INT NOT NULL DEFAULT 0 COMMENT 'Units on hand',
  PRIMARY KEY (id),
  UNIQUE KEY uq_products_sku (sku),
  FULLTEXT KEY ft_products_name (name)
) COMMENT='Items for sale';
CREATE TABLE orders (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT COMMENT 'Order ID',
  customer_id BIGINT UNSIGNED NOT NULL COMMENT 'Who ordered',
  status VARCHAR(20) NOT NULL DEFAULT 'pending' COMMENT 'pending, paid, shipped',
  total DECIMAL(12,2) NOT NULL COMMENT 'Order total',
  ordered_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT 'Order time',
  PRIMARY KEY (id),
  KEY idx_orders_customer_recent (customer_id, ordered_at DESC),
  CONSTRAINT fk_orders_customer FOREIGN KEY (customer_id) REFERENCES customers (id)
) COMMENT='One row per checkout';
CREATE TABLE order_items (
  order_id BIGINT UNSIGNED NOT NULL COMMENT 'Parent order',
  product_id BIGINT UNSIGNED NOT NULL COMMENT 'Product bought',
  quantity INT NOT NULL DEFAULT 1 COMMENT 'Units bought',
  unit_price DECIMAL(10,2) NOT NULL COMMENT 'Price at checkout',
  PRIMARY KEY (order_id, product_id),
  CONSTRAINT fk_items_order FOREIGN KEY (order_id) REFERENCES orders (id),
  CONSTRAINT fk_items_product FOREIGN KEY (product_id) REFERENCES products (id)
) COMMENT='Products in an order';
CREATE TABLE tmp_import (id INT);
CREATE VIEW daily_sales AS SELECT DATE(ordered_at) AS day, SUM(total) AS revenue FROM orders GROUP BY DATE(ordered_at);
